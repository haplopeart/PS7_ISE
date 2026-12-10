using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Management.Automation;
using System.Management.Automation.Host;
using System.Management.Automation.Language;
using System.Management.Automation.Runspaces;
using System.Text;
using System.Threading;
using Microsoft.Win32;

namespace PowerShellEngineHost;

/// <summary>
/// The interactive PowerShell session: a runspace running on its own thread, an input
/// queue filled by the front-end and an output queue drained by the front-end.
/// This is the same shape the real ISE console uses (prompt -> read line -> invoke).
/// </summary>
public sealed class Session
{
    private const int MaxChunk = 1600;

    private readonly ConcurrentQueue<OutputEvent> _events = new();
    private readonly BlockingCollection<string> _input = new(new ConcurrentQueue<string>());
    private readonly ConcurrentQueue<char> _keys = new();
    private readonly StringBuilder _pending = new();
    private readonly CommandMetadata _metadata = new();

    private Runspace _runspace;
    private ISEHost _host;
    private Thread _worker;
    private PowerShell _running;

    /// <summary>
    /// Set by Ctrl+C and cleared when the next line is taken up. It covers the moment between Enter
    /// and <see cref="Run"/> having a pipeline in hand to stop: an interrupt that lands there has
    /// nothing to stop yet, and before it was written there it was simply lost, leaving the user
    /// pressing the one emergency control in the window while `Start-Sleep 600` ran to its end.
    /// </summary>
    private volatile bool _stopRequested;

    /// <summary>
    /// Guards the runspace, because only one thread may have a pipeline on it - or read its
    /// session state - at a time. The prompt loop holds it for as long as a command runs; the
    /// protocol thread takes it, without waiting, to answer a Tab completion or a command
    /// metadata request, and says "busy" when it cannot have it. A submitted command is the one
    /// thing that waits for it, which is the direction that matters: a panel request can never
    /// be standing on the runspace when a command starts. Asking the same runspace a second
    /// question while it is executing is not merely untidy - it is the kind of thing that ends
    /// the process rather than the pipeline.
    /// </summary>
    private readonly object _runspaceGate = new();

    /// <summary>
    /// How long a submitted command waits for the runspace while a command list is being read.
    /// A command cannot overtake a list that is already being written - both are handled by the
    /// thread that reads the front end's commands, so the line simply waits its turn - which
    /// makes this the bound on how long the prompt can appear to do nothing. Reading the list is
    /// a second the first time and a twentieth afterwards, so two seconds is generous, and a
    /// read wedged longer than that is a reason to say so rather than to wait forever. The
    /// protocol thread can also be holding the gate for a Tab completion, which is the same
    /// trade: it is one line waiting for another line, and bounded either way.
    /// </summary>
    private static readonly TimeSpan GateWait = TimeSpan.FromSeconds(2);

    private int _exitCode;
    private volatile bool _exit;
    private volatile bool _inputRequested;
    private volatile bool _busy;

    /// <summary>The prompt the loop last printed, kept so it can be printed again after the
    /// front end clears the console pane.</summary>
    private volatile string _lastPrompt = string.Empty;

    /// <summary>The directory the prompt last showed, for the moment the runspace is busy.</summary>
    private volatile string _lastCwd = string.Empty;

    /// <summary>Signaled once the prompt loop is over, whatever ended it.</summary>
    public System.Threading.ManualResetEventSlim Closed { get; } = new System.Threading.ManualResetEventSlim(false);

    /// <summary>
    /// Verifies, in a fresh runspace, which of the modules the command index lists can actually
    /// be imported into PowerShell 7. It runs on its own thread, takes nothing from the user's
    /// session, and reports one verdict at a time through the same output queue as the console.
    /// </summary>
    private ModuleVerifier _verifier;

    /// <summary>
    /// The debugger service: breakpoints, stops, stepping, and the variable/call-stack reads
    /// that only work while execution is held. Created once with the session, attached to the
    /// runspace before the first prompt so the very first script is already breakable.
    /// </summary>
    private DebugService _debugger = new();

    public CommandMetadata GetMetadata() => _metadata;

    public int ExitCode => _exitCode;
    public bool IsBusy => _busy;
    public bool InputRequested => _inputRequested;
    public bool Ended => _exit;

    /// <summary>True when ReadKey can return a keystroke without blocking.</summary>
    public bool KeyAvailable => !_keys.IsEmpty;

    /// <summary>
    /// Tab completion, via the same TabExpansion2 machinery the real console uses. It reads the
    /// same runspace the prompt loop is using, so it holds the gate for as long as it takes -
    /// which can be a while, because completing a word can autoload a module.
    /// </summary>
    public IEnumerable<CompletionResult> GetCompletions(string input, int caret)
    {
        if (_runspace == null || _busy) return Array.Empty<CompletionResult>();
        if (!Monitor.TryEnter(_runspaceGate, TimeSpan.Zero)) return Array.Empty<CompletionResult>();

        PowerShell ps = null;
        try
        {
            if (_busy || _runspace == null) return Array.Empty<CompletionResult>();
            caret = Math.Clamp(caret, 0, input.Length);
            ps = PowerShell.Create();
            ps.Runspace = _runspace;
            var completion = CommandCompletion.CompleteInput(input, caret, null, ps);
            if (completion?.CompletionMatches != null) return completion.CompletionMatches;
            return Array.Empty<CompletionResult>();
        }
        catch
        {
            return Array.Empty<CompletionResult>();
        }
        finally
        {
            ps?.Dispose();
            Monitor.Exit(_runspaceGate);
        }
    }

    /// <summary>
    /// Command metadata for the Commands panel. Given back as <c>null</c> when the session
    /// cannot be asked - a command is running, the runspace is gone, or the gate is held by
    /// something else - which is the one answer the panel needs: ask again when the console says
    /// it is parked. A scan that read nothing is thrown rather than answered, because waiting for
    /// a command that has already finished would send the panel round in circles.
    ///
    /// The fast test is <c>_busy</c>; the gate is what makes it true, because a request can
    /// arrive between that test and the pipeline it is about to create, and the runspace must
    /// never be stood on twice.
    /// </summary>
    public string GetCommandIndex(bool rescan)
    {
        if (_runspace == null || _busy) return null;
        if (!Monitor.TryEnter(_runspaceGate, TimeSpan.Zero)) return null;

        try
        {
            // Asked again on the far side of the gate: a command may have started, and the
            // runspace may be the one that has just been disposed.
            if (_busy || _runspace == null) return null;
            if (rescan) _metadata.Invalidate();
            return _metadata.BuildIndex(_runspace);
        }
        finally
        {
            Monitor.Exit(_runspaceGate);
        }
    }

    /// <summary>
    /// Detail for one command, or <c>null</c> when the session cannot answer right now. Throws
    /// when the name is not a command, which is how the front end is told "no such command"
    /// rather than being handed an empty pane.
    /// </summary>
    public string GetCommandDetail(string name)
    {
        if (_runspace == null || _busy) return null;
        if (!Monitor.TryEnter(_runspaceGate, TimeSpan.Zero)) return null;

        try
        {
            if (_busy || _runspace == null) return null;
            return _metadata.BuildDetail(_runspace, name);
        }
        finally
        {
            Monitor.Exit(_runspaceGate);
        }
    }

    /// <summary>Starts the session and its reader thread.</summary>
    public void Start()
    {
        if (_worker != null) return;

        EnsureCurrentPath();
        EnsureModulePath();

        var iss = InitialSessionState.CreateDefault2();
        if (OperatingSystem.IsWindows())
        {
            // Only Windows has an execution policy to satisfy: the setter itself is answered with
            // "operation is not supported on this platform" from inside Runspace.Open anywhere
            // else, where nothing blocks a script - which is the outcome this was after.
            iss.ExecutionPolicy = Microsoft.PowerShell.ExecutionPolicy.Bypass;
        }
        iss.ApartmentState = ApartmentState.STA;

        _runspace = RunspaceFactory.CreateRunspace(_host = new ISEHost(this), iss);
        _runspace.Open();

        // Attach the debugger before the first prompt, so the very first script is breakable.
        _debugger.Attach(this, _runspace);

        // A rich text control cannot draw ANSI escapes, so ask the engine for plain text.
        InvokeSetup("$PSStyle.OutputRendering = 'PlainText'");
        // Keep the child console programs from painting the GUI with escape codes.
        InvokeSetup("$env:TERM = 'dumb'");

        // The user's own PowerShell, if they keep one. A custom prompt, a set of aliases, a
        // preferred colour: all of it lives in the profile, and an ISE that did not run it was an
        // ISE where the user's setup had to be done again by hand every time it opened.
        LoadProfiles();

        // Whatever the profiles left the colours at is the session's idea of normal from here: the
        // prompt is drawn in it, and each command goes back to it when it finishes.
        _host.RawInterface.CaptureDefaults();

        // The banner comes after the profile, in the colours the profile asked for, which is both
        // the order the real console uses and the reason a profile that sets a foreground colour
        // visibly does something the moment the window opens.
        EmitSession(EventKinds.Output, GetBanner());

        // The verifier runs after everything else is set up, so it is not asked about a module
        // until the user has a list to look at. It uses a runspace of its own, so it never
        // touches the session's: importing a module there would change the prompt the user sees.
        _verifier = new ModuleVerifier(this);
        _verifier.Start();

        _worker = new Thread(Loop) { IsBackground = true, Name = "PS7-ISE-Session" };
        _worker.Start();
    }

    /// <summary>
    /// The startup banner. PowerShell's own text is not reachable as an API from a host - there is
    /// no banner property to ask for one - so this says the two lines that matter and honours the
    /// one switch that is real: <c>$NoLogo</c>, which is how a user turns startup text off, and a
    /// profile that sets it is a profile talking about this session.
    /// </summary>
    private string GetBanner()
    {
        if (GetVariable("if ($NoLogo) { 'hidden' }") == "hidden") return string.Empty;

        return "PowerShell " + GetVariable("$PSVersionTable.PSVersion") + Environment.NewLine +
               "Copyright (C) Microsoft Corporation. All rights reserved." +
               Environment.NewLine + Environment.NewLine;
    }

    /// <summary>
    /// Dot-sources the four profiles PowerShell itself runs at startup, in PowerShell's own order,
    /// and reports one that fails instead of dying with it.
    ///
    /// The four paths are PowerShell's own names for them, which leaves the question of which one
    /// is named after this host answered the way PowerShell answers it: the host-named file is the
    /// one the product asks for, so the profile you wrote for PowerShell 7 is the one this ISE
    /// runs. <c>$PROFILE</c> is where those names live, and it is asked for first - but it is not
    /// guaranteed here, because the automatic variable is something the PowerShell executable sets
    /// up on the way in, and this is a host that was not started by it. Measured: in this runspace
    /// <c>$PROFILE</c> is empty, so the fallback below is not a hypothetical. It builds the same
    /// four names from <c>$PSHome</c> and the Documents folder, which is the same pair of anchors
    /// PowerShell itself uses, so both routes reach the same files.
    ///
    /// Each file is dot-sourced into the session's global scope, because that is what dot-sourcing
    /// is for: a function a profile defines has to still exist when the prompt is drawn, not go
    /// away with the pipeline that read the file.
    /// </summary>
    private void LoadProfiles()
    {
        // The toolbar's shield relaunches this program elevated, and a profile is a script in the
        // user's own Documents folder - a file that any program running as that ordinary user can
        // rewrite. Dot-sourcing it here would hand that file the right to run as Administrator, so
        // an elevated session starts without them and says why. `PS7ISE_LOAD_PROFILES=1` is the way
        // back for the person who owns the profile and wants it in the elevated window as well.
        if (IsElevated() && string.IsNullOrEmpty(Environment.GetEnvironmentVariable("PS7ISE_LOAD_PROFILES")))
        {
            Emit(EventKinds.Output, ConsoleColor.DarkYellow, ConsoleColor.Black,
                "Running as Administrator: the PowerShell profiles are not loaded, because they are"
                + " files an ordinary process could change. Set PS7ISE_LOAD_PROFILES=1 to load them."
                + Environment.NewLine);
            return;
        }

        const string script = @"
$p = Get-Variable -Name PROFILE -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Value
if ($null -ne $p -and $p.CurrentUserCurrentHost) {
    $p.AllUsersAllHosts, $p.AllUsersCurrentHost, $p.CurrentUserAllHosts, $p.CurrentUserCurrentHost
} else {
    $hostName = 'Microsoft.PowerShell_profile.ps1'
    $forAll = $PSHome
    $forUser = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'PowerShell'
    (Join-Path $forAll 'profile.ps1'),
    (Join-Path $forAll $hostName),
    (Join-Path $forUser 'profile.ps1'),
    (Join-Path $forUser $hostName)
}
";
        string[] paths;
        try
        {
            lock (_runspaceGate)
            {
                using var ps = PowerShell.Create();
                ps.Runspace = _runspace;
                ps.AddScript(script, useLocalScope: true);
                paths = ps.Invoke().Select(static r => r?.ToString() ?? string.Empty).ToArray();
            }
        }
        catch (Exception ex)
        {
            // No profile paths means no profiles, which is a thinner loss than no shell.
            Emit(EventKinds.Error, ConsoleColor.Red, ConsoleColor.Black,
                "Could not read the profile paths: " + ex.Message + Environment.NewLine);
            return;
        }

        foreach (string path in paths)
        {
            if (_exit) return;
            if (string.IsNullOrWhiteSpace(path)) continue;

            string file = path.Trim();
            if (!File.Exists(file)) continue;

            try
            {
                lock (_runspaceGate)
                {
                    using var ps = PowerShell.Create();
                    ps.Runspace = _runspace;
                    // Dot-sourced with the path as a quoted literal: the file is a path the user
                    // owns, not an expression to evaluate. The leading dot is what keeps their
                    // definitions in the session instead of in a scope that ends with the
                    // pipeline, and there is no -LiteralPath to pass here - the dot operator takes
                    // a path positionally and nothing else, which is what the quoting is for.
                    ps.AddScript(". '" + file.Replace("'", "''") + "'", useLocalScope: false);
                    ps.Invoke();

                    // A profile that writes an error line is a profile with a line to fix, and the
                    // user should see which line, so these go to the console the way any other
                    // error does. The next profile is still read.
                    foreach (var error in ps.Streams.Error)
                        Emit(EventKinds.Error, ConsoleColor.Red, ConsoleColor.Black, FormatError(error));
                }
            }
            catch (PipelineStoppedException)
            {
                // Stopped with Ctrl+C while still starting up: carry on without the rest of the
                // profile, which is the same bargain as stopping any other command.
                Emit(EventKinds.Output, ConsoleColor.DarkYellow, ConsoleColor.Black,
                    "The profile was stopped before it finished." + Environment.NewLine);
                return;
            }
            catch (Exception ex)
            {
                Emit(EventKinds.Error, ConsoleColor.Red, ConsoleColor.Black,
                    Path.GetFileName(file) + ": " + ex.Message + Environment.NewLine);
            }
        }
    }

    /// <summary>
    /// True when this process is running with an elevated token. The shield button asks Windows for
    /// exactly that, and the answer decides whether the files in the user's own folders may be run.
    /// </summary>
    private static bool IsElevated()
    {
        try
        {
            var identity = System.Security.Principal.WindowsIdentity.GetCurrent();
            var principal = new System.Security.Principal.WindowsPrincipal(identity);
            return principal.IsInRole(System.Security.Principal.WindowsBuiltInRole.Administrator);
        }
        catch
        {
            // A host that cannot ask about its own token does not refuse the profile over it.
            return false;
        }
    }

    private void InvokeSetup(string script)
    {
        try
        {
            // The prompt loop's own reads of the runspace wait for the gate rather than giving
            // up on it: a setup script, a version number and a prompt all have to be right, and
            // the protocol thread holding the gate is never waiting for anything in return.
            lock (_runspaceGate)
            {
                using var ps = PowerShell.Create();
                ps.Runspace = _runspace;
                ps.AddScript(script);
                ps.Invoke();
            }
        }
        catch
        {
            // Not fatal: older engines simply do not have $PSStyle.
        }
    }

    /// <summary>
    /// Puts the modules published next to this assembly first and keeps everything else the
    /// machine offers, in the order PowerShell itself would use.
    ///
    /// The Windows PowerShell 5.1 locations used to be dropped here on the theory that a 5.1
    /// module cannot load into PowerShell 7. That is only true of the compiled ones, and the
    /// cost of dropping them was worse than the problem: it hid commands that PowerShell 7
    /// runs perfectly well, because the 5.1 module directories are where Windows keeps its
    /// cmdlets. `Get-WindowsUpdateLog`, for one, comes from the `WindowsUpdate` module in
    /// `C:\WINDOWS\system32\WindowsPowerShell\v1.0\Modules` and from nowhere else, so the
    /// script a user writes in the original ISE stopped working here. Microsoft's own pwsh
    /// keeps those entries in `$env:PSModulePath` and simply prefers its own, so this does
    /// the same: ours first, the inherited set after it, nothing removed.
    /// </summary>
    private static void EnsureModulePath()
    {
        string home = Path.TrimEndingDirectorySeparator(AppContext.BaseDirectory);
        var parts = new List<string>();

        void Add(string path)
        {
            if (string.IsNullOrWhiteSpace(path) || !Directory.Exists(path)) return;
            string full = Path.TrimEndingDirectorySeparator(path);
            foreach (string seen in parts)
            {
                if (string.Equals(seen, full, StringComparison.OrdinalIgnoreCase)) return;
            }
            parts.Add(full);
        }

        Add(Path.Combine(home, "Modules"));
        Add(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments), "PowerShell", "Modules"));
        Add(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles), "PowerShell", "Modules"));

        string inherited = Environment.GetEnvironmentVariable("PSModulePath") ?? string.Empty;
        foreach (string entry in inherited.Split(Path.PathSeparator, StringSplitOptions.RemoveEmptyEntries))
        {
            Add(entry);
        }

        if (parts.Count > 0)
        {
            Environment.SetEnvironmentVariable("PSModulePath",
                string.Join(Path.PathSeparator.ToString(), parts));
        }
    }

    /// <summary>
    /// Rebuilds the process PATH from the registry, so the profile's native tools resolve the way
    /// they do in a fresh shell.
    ///
    /// A host launched by an installer, a shortcut or an IDE carries that launcher's PATH, which
    /// can predate a PATH update - or simply omit the per-user %LOCALAPPDATA%\Microsoft\WindowsApps
    /// aliases that is where an app installed the oh-my-posh way keeps its executable. There the
    /// `oh-my-posh` the user's profile calls on line one lives, and a profile that cannot find it
    /// fails with "The term 'oh-my-posh' is not recognized" while every ordinary terminal works.
    /// The registry is where a PATH change actually lands, and it is what a new interactive shell
    /// is handed: merge the machine value and the user value, each %var%-expanded, into whatever
    /// the launcher supplied - keep its entries, drop nothing - and the profile finds the same
    /// tools the user's own terminal does.
    /// </summary>
    private static void EnsureCurrentPath()
    {
        if (!OperatingSystem.IsWindows())
        {
            // The registry is where a PATH change actually lands on Windows. There is no second
            // source of it here: what the launcher supplied is what a child inherits, so there is
            // nothing to merge and no key to open.
            return;
        }

        var entries = new List<string>(
            (Environment.GetEnvironmentVariable("PATH") ?? string.Empty)
                .Split(Path.PathSeparator, StringSplitOptions.RemoveEmptyEntries));

        void Add(string value)
        {
            foreach (string entry in Environment.ExpandEnvironmentVariables(value)
                .Split(Path.PathSeparator, StringSplitOptions.RemoveEmptyEntries))
            {
                if (entries.Contains(entry, StringComparer.OrdinalIgnoreCase)) continue;
                entries.Add(entry);
            }
        }

        Add(RegistryValue(Registry.LocalMachine,
            @"SYSTEM\CurrentControlSet\Control\Session Manager\Environment", "Path"));
        Add(RegistryValue(Registry.CurrentUser, @"Environment", "Path"));

        Environment.SetEnvironmentVariable("PATH",
            string.Join(Path.PathSeparator.ToString(), entries));
    }

    /// <summary>Reads a REG_SZ/REG_EXPAND_SZ string from a registry key, or empty if the key or value is absent.</summary>
    private static string RegistryValue(RegistryKey root, string subKey, string name)
    {
        using RegistryKey key = root.OpenSubKey(subKey);
        return key?.GetValue(name) as string ?? string.Empty;
    }

    private string GetVariable(string expr)
    {
        try
        {
            lock (_runspaceGate)
            {
                using var ps = PowerShell.Create();
                ps.Runspace = _runspace;
                ps.AddScript(expr);
                var r = ps.Invoke();
                return r.Count > 0 ? r[0].ToString() : "?";
            }
        }
        catch
        {
            return "?";
        }
    }

    // ---------------------------------------------------------------- main loop

    private void Loop()
    {
        try
        {
            while (!_exit)
            {
                string promptText = _pending.Length > 0 ? ">> " : GetPrompt();
                if (_exit) break;
                _lastPrompt = promptText;
                EmitSession(EventKinds.Output, promptText);

                RequestInput();
                string line;
                try
                {
                    line = _input.Take();
                }
                catch (InvalidOperationException)
                {
                    break;
                }
                if (line == null || _exit) break;

                _inputRequested = false;

                // "exit" has to be handled here: it does not tear the runspace down.
                if (_pending.Length == 0 && IsExitCommand(line, out int code))
                {
                    _exitCode = code;
                    _exit = true;
                    break;
                }

                _pending.Append(line).Append("\r\n");
                string script = _pending.ToString();

                if (!IsComplete(script)) continue;

                _pending.Clear();
                if (string.IsNullOrWhiteSpace(script)) continue;

                Execute(script);
            }
        }
        catch (Exception ex)
        {
            Emit(EventKinds.Error, ConsoleColor.Red, ConsoleColor.Black, "Host error: " + ex.Message + Environment.NewLine);
        }
        finally
        {
            // Once the shell is done the front-end must stop offering an input line.
            if (!_exit) RequestInput();
            Closed.Set();
        }
    }

    private static bool IsExitCommand(string line, out int code)
    {
        code = 0;
        var trimmed = line.Trim();
        if (trimmed.Length == 0) return false;

        const string exitWord = "exit";
        if (!trimmed.StartsWith(exitWord, StringComparison.OrdinalIgnoreCase)) return false;
        if (trimmed.Length > exitWord.Length && !char.IsWhiteSpace(trimmed[exitWord.Length]) && trimmed[exitWord.Length] != ';')
            return false;

        var rest = trimmed.Substring(exitWord.Length).Trim().TrimEnd(';').Trim();
        if (rest.Length == 0) return true;
        return int.TryParse(rest, NumberStyles.Integer, CultureInfo.InvariantCulture, out code);
    }

    /// <summary>
    /// Parse errors that mean "keep reading" rather than "this is broken". The engine
    /// keeps its own IsCompleteInput internal, so the same signals are derived here.
    /// </summary>
    private static readonly HashSet<string> IncompleteIds = new(StringComparer.OrdinalIgnoreCase)
    {
        "MissingEndCurlyBrace",
        "MissingEndParenthesisInExpression",
        "MissingEndParenthesisInSubexpression",
        "MissingEndParenthesisInFunctionParameterList",
        "MissingEndParenthesisAfterStatement",
        "MissingEndParenthesisInMethodCall",
        "MissingArrayIndexExpression",
        "MissingPropertyName",
        "TerminatorExpectedAtEndOfString",
        "IncompleteString",
        "ExpectedExpression",
        "ExpectedValueExpression",
        "EmptyPipeElement",
        "MissingStatementBlock",
        "MissingSwitchConditionExpression",
        "MissingWhileOrUntilInDoWhile",
        "PipelineValueRequired",
        "MissingEndSquareBracket",
        "MissingTypename",
        "MissingAttributeArgument",
    };

    private static bool IsComplete(string script)
    {
        try
        {
            Parser.ParseInput(script, out Token[] _, out ParseError[] errors);

            foreach (var error in errors)
            {
                if (IncompleteIds.Contains(error.ErrorId)) return false;
            }

            // A trailing backtick continues the line even though it parses cleanly.
            string trimmed = script.TrimEnd();
            if (trimmed.EndsWith("`", StringComparison.Ordinal) &&
                !trimmed.EndsWith("``", StringComparison.Ordinal))
            {
                return false;
            }

            return true;
        }
        catch
        {
            return true;
        }
    }

    private string GetPrompt()
    {
        try
        {
            lock (_runspaceGate)
            {
                using var ps = PowerShell.Create();
                ps.Runspace = _runspace;
                ps.AddScript("prompt", useLocalScope: true);
                var results = ps.Invoke();
                if (ps.HadErrors) throw new RuntimeException("prompt failed");

                if (results.Count > 0)
                    return string.Concat(results.Select(static r => r?.ToString() ?? string.Empty));
            }
        }
        catch
        {
            // fall through to the built-in prompt
        }

        string cwd = CurrentLocation();
        return "PS " + cwd + "> ";
    }

    /// <summary>
    /// The directory to print in the prompt. Reading a variable is runspace work, so it goes
    /// through the gate like everything else; the prompt is only ever drawn while the loop is
    /// parked, which means the gate is nearly always free, and the last known directory is a
    /// good enough answer in the one case where it is not.
    /// </summary>
    private string CurrentLocation()
    {
        if (!Monitor.TryEnter(_runspaceGate, TimeSpan.Zero)) return _lastCwd;

        try
        {
            object pwd = _runspace?.SessionStateProxy.GetVariable("PWD");
            string cwd = pwd == null ? _lastCwd : (Convert.ToString(pwd) ?? _lastCwd);
            _lastCwd = cwd;
            return cwd;
        }
        catch
        {
            return _lastCwd;
        }
        finally
        {
            Monitor.Exit(_runspaceGate);
        }
    }

    // ---------------------------------------------------------------- execution

    private void Execute(string script)
    {
        // Claiming the runspace before taking the gate, so a metadata request that is between
        // its "is the session free" test and its own pipeline sees this and steps back.
        _busy = true;
        // The front-end echoes the newline for the submitted line, so these boundary
        // events carry state only.
        Emit(EventKinds.CommandStarted, ConsoleColor.Gray, ConsoleColor.Black, string.Empty);

        // Waiting rather than testing. A submitted command cannot overtake a command list that
        // is being written - the same thread handles both - so this is the wait that makes, and
        // bounds, that queueing: reading the list is a second at the outside, and past the bound
        // the line says so in the console instead of being swallowed. It cannot deadlock: the
        // protocol thread waits for nothing here, it only gives way.
        bool held = Monitor.TryEnter(_runspaceGate, GateWait);

        if (held)
        {
            try
            {
                Run(script);
            }
            finally
            {
                Monitor.Exit(_runspaceGate);
            }
        }
        else
        {
            Emit(EventKinds.Error, ConsoleColor.Red, ConsoleColor.Black,
                "The command list is still being read. Try again in a moment." + Environment.NewLine);
        }

        // The gate is back, so a metadata request may have the runspace again from here on.
        _busy = false;

        Emit(EventKinds.CommandFinished, ConsoleColor.Gray, ConsoleColor.Black, string.Empty);
    }

    /// <summary>Runs one submitted line on the runspace, which the caller must be holding.</summary>
    private void Run(string script)
    {
        PowerShell ps = null;
        try
        {
            _stopRequested = false;
            ps = PowerShell.Create();
            ps.Runspace = _runspace;

            // Named as *the* running pipeline before the script is added to it, not after. Building
            // the pipeline is where the milliseconds go - parsing a pasted block, adding Out-Default
            // - and Ctrl+C arrives on the protocol thread: it used to find nothing here in that
            // window, so the interrupt was dropped with nobody to take it, `Start-Sleep 600` ran to
            // its end, and the one emergency control in the window looked dead.
            _running = ps;

            ps.AddScript(script);
            // Out-Default gives us exactly what the console would have shown:
            // formatted tables, colours, Write-Host, warnings, verbose and debug lines.
            ps.AddCommand("Out-Default");

            if (_stopRequested)
            {
                // Asked for while this was being put together, and answered now that there is
                // something to answer it with. Starting it anyway would be the opposite of what
                // the key meant.
                Emit(EventKinds.Output, ConsoleColor.DarkYellow, ConsoleColor.Black,
                    "Stop-Processing: the command was stopped before it started." + Environment.NewLine);
                return;
            }

            ps.Invoke();
            _running = null;

            foreach (var error in ps.Streams.Error)
                Emit(EventKinds.Error, ConsoleColor.Red, ConsoleColor.Black, FormatError(error));

            // Clear so a reused pipeline does not replay old records.
            ps.Streams.Error.Clear();
        }
        catch (PipelineStoppedException)
        {
            Emit(EventKinds.Output, ConsoleColor.DarkYellow, ConsoleColor.Black,
                "Stop-Processing: the command was stopped by the user." + Environment.NewLine);
        }
        catch (Exception ex)
        {
            Emit(EventKinds.Error, ConsoleColor.Red, ConsoleColor.Black, ex.Message + Environment.NewLine);
        }
        finally
        {
            // Let go of the pipeline before disposing it: PowerShell's own Dispose insists the
            // state has already left Executing, and Stop() may be reaching for the same object
            // from the protocol thread. _busy is the caller's to clear, once the gate is back.
            _running = null;
            ps?.Dispose();
        }
    }

    private string FormatError(ErrorRecord error)
    {
        try
        {
            using var ps = PowerShell.Create();
            ps.Runspace = _runspace;
            ps.AddCommand("Out-String").AddParameter("Width", 120);
            var results = ps.Invoke(new object[] { error });
            var text = string.Concat(results.Select(static r => r?.ToString() ?? string.Empty));
            if (!string.IsNullOrWhiteSpace(text)) return StripAnsi(text);
        }
        catch
        {
            // fall through
        }
        return StripAnsi(error.ToString()) + Environment.NewLine;
    }

    /// <summary>
    /// Stops the running command (Ctrl+C equivalent). Safe from any thread. It gives up a
    /// command list too: from the front end the two cannot overlap, since the thread answering a
    /// list is not reading the interrupt, but shutting down goes through here first, and that is
    /// where a wedged read is worth stopping - the runspace is about to be disposed.
    /// </summary>
    public void Stop()
    {
        _metadata.Cancel();
        // Written before the pipeline is reached for, not after: `Run` names the pipeline as it
        // builds it, so an interrupt that lands in the building is waiting on the flag for the
        // object it belongs to instead of being dropped on the floor.
        _stopRequested = true;
        try
        {
            _running?.Stop();
        }
        catch
        {
            // ignore: the pipeline may already be finished
        }
    }

    /// <summary>
    /// Prints the prompt again after the front end wiped the console pane. Without this a
    /// cleared pane stays empty and the user types into blank space. Only valid while the
    /// loop is actually sitting at that prompt, which is also what makes it safe to read
    /// the prompt text from another thread: no pipeline is running at that point.
    /// </summary>
    public void RedrawPrompt()
    {
        if (!_inputRequested) return;
        EmitSession(EventKinds.Output, _lastPrompt);
    }

    /// <summary>
    /// Emits something the shell itself is saying - the prompt, mostly - in the session's own
    /// colours rather than the colours whatever ran last happened to leave behind. Those defaults
    /// are what the profile asked for, which is what "the colours defined in the PowerShell
    /// environment" means for a host that has no console buffer of its own.
    /// </summary>
    private void EmitSession(int kind, string text)
    {
        ISERawUserInterface raw = _host?.RawInterface;
        Emit(kind,
            raw?.DefaultForegroundColor ?? ConsoleColor.Gray,
            raw?.DefaultBackgroundColor ?? ConsoleColor.Black,
            text);
    }

    /// <summary>Queues a line typed by the user.</summary>
    public bool SubmitLine(string line)
    {
        if (_exit) return false;
        foreach (char c in line ?? string.Empty) _keys.Enqueue(c);
        _input.Add(line ?? string.Empty);
        return true;
    }

    /// <summary>
    /// Queues a command for the debugger while the session is stopped. Called by the protocol
    /// thread when the debugger stop handler has reported its presence and accepted a request.
    /// The command runs on the runspace thread, and the reply comes back as a series of
    /// debug protocol records that the front end knows how to parse.
    /// </summary>
    /// <summary>
    /// Offers a debugger request to the stop loop. True when execution was held and the
    /// request was taken; false when it was not, which means nobody is going to answer it and
    /// the caller owes the front end a refusal.
    /// </summary>
    public bool TryQueueDebugRequest(string verb, string argument)
    {
        if (_debugger == null) return false;
        try { return _debugger.TryQueue(verb, argument); }
        catch (InvalidOperationException) { return false; }
    }

    /// <summary>
    /// Answers a breakpoint request. Breakpoints belong to the debugger rather than to a stop,
    /// so this runs on the protocol thread and works whether or not execution is held; see
    /// <see cref="DebugService.TryAnswerBreakpoints"/>.
    /// </summary>
    /// <param name="verb">"b" to edit a breakpoint, "l" to list them.</param>
    /// <param name="argument">The edit, empty for a plain listing.</param>
    /// <returns>
    /// True when this was a breakpoint request and has been answered here, which is how the
    /// caller knows not to refuse a request it has already replied to.
    /// </returns>
    public bool DebugBreakpoints(string verb, string argument)
    {
        try { return _debugger != null && _debugger.TryAnswerBreakpoints(verb, argument); }
        // The answer the caller is waiting for has to go out either way, so a failure is
        // reported as a refusal of the request rather than as nothing at all.
        catch (Exception ex) { DebugNotice(ex.Message); return true; }
    }

    /// <summary>
    /// Refuses a debugger request that never reached the stop loop, in the same shape as a
    /// real reply. See <see cref="DebugService.Notice"/>.
    /// </summary>
    public void DebugNotice(string message)
    {
        try { _debugger?.Notice(message); } catch { }
    }

    /// <summary>
    /// Answers a debugger request with a failure, in the same shape as a real reply, so the
    /// pane that asked explains itself instead of going on waiting for an answer. It is not
    /// written to the console pane: a call stack that could not be read is news about the
    /// Variables pane, not something the user typed at a prompt and expects to see between
    /// two prompts.
    /// </summary>
    public void DebugError(string message) => DebugNotice(message);

    public void RequestExit(int code)
    {
        _exitCode = code;
        _exit = true;
        try { _input.Add(string.Empty); } catch { }
        Stop();
        Closed.Set();
    }

    public void Shutdown()
    {
        _verifier?.Stop();
        _exit = true;
        try { _input.Add(string.Empty); } catch { }
        Stop();
        try { _input.CompleteAdding(); } catch { }
        try { _worker?.Join(TimeSpan.FromSeconds(2)); } catch { }

        // Stop() above has already asked a command list to give up, so the wait is for a read
        // that is on its way out. It is worth waiting: disposing a runspace from under a
        // pipeline that is using it is the one thing the gate exists to prevent, and this is
        // the only place the runspace leaves.
        bool held = Monitor.TryEnter(_runspaceGate, GateWait);
        try
        {
            // Only with the gate actually in hand. Disposing a runspace from under a pipeline that
            // is still using it is the one thing the gate exists to prevent, and a pipeline that
            // has not come round in `GateWait` is one that is not going to: this process exits a
            // line later and the operating system takes the rest apart. Letting go is the safe
            // half of a shutdown - it is what lets the worker thread finish and write its own
            // closing records instead of being pulled out from under them.
            if (held) _runspace?.Dispose();
        }
        catch
        {
            // A runspace that will not close is not worth the exit over.
        }
        finally
        {
            _runspace = null;
            if (held) Monitor.Exit(_runspaceGate);
        }

        Closed.Set();
    }

    // ---------------------------------------------------------------- input side

    /// <summary>Called by PSHostUserInterface.ReadLine (Read-Host and friends).</summary>
    public string ReadLine()
    {
        RequestInput();
        string line = _input.Take();
        _inputRequested = false;
        return line ?? string.Empty;
    }

    /// <summary>
    /// Called by PSHostUserInterface.ReadLineAsSecureString: the same line, asked for in a way the
    /// front-end can see, so it can hide what is typed. The text still travels over the same pipe
    /// and is still handed back whole - a password the shell cannot see is not a password.
    /// </summary>
    public string ReadLineMasked()
    {
        RequestInput(masked: true);
        string line = _input.Take();
        _inputRequested = false;
        return line ?? string.Empty;
    }

    public KeyInfo ReadKey(bool includeKeyDown)
    {
        if (_keys.Count == 0)
        {
            RequestInput();
            string line = _input.Take();
            _inputRequested = false;
            foreach (char c in (line ?? string.Empty)) _keys.Enqueue(c);
            _keys.Enqueue('\r');
        }
        _keys.TryDequeue(out char ch);
        return new KeyInfo(VirtualKeyFor(ch), ch, (ControlKeyStates)0, includeKeyDown);
    }

    /// <summary>Maps a character to the virtual key code a console would report.</summary>
    private static int VirtualKeyFor(char ch)
    {
        if (ch >= 'a' && ch <= 'z') return ch - 'a' + 'A';
        if (ch >= 'A' && ch <= 'Z') return ch;
        if (ch >= '0' && ch <= '9') return ch;
        if (ch == '\r' || ch == '\n') return 0x0D;
        if (ch == '\t') return 0x09;
        if (ch == '\x1b') return 0x1B;
        return 0;
    }

    public void FlushInput()
    {
        while (_input.TryTake(out _)) { }
        while (_keys.TryDequeue(out _)) { }
    }

    private void RequestInput(bool masked = false)
    {
        _inputRequested = true;
        Emit(masked ? EventKinds.InputMasked : EventKinds.InputRequested,
             ConsoleColor.Gray, ConsoleColor.Black, CurrentLocation());
    }

    // ---------------------------------------------------------------- output side

    /// <summary>Adds an event to the queue the front-end drains, split into printable chunks.</summary>
    public void Emit(int kind, ConsoleColor fg, ConsoleColor bg, string text)
    {
        text = StripAnsi(text ?? string.Empty);
        if (text.Length == 0 && kind == EventKinds.Output) return;

        for (int i = 0; i < text.Length; i += MaxChunk)
        {
            int len = Math.Min(MaxChunk, text.Length - i);
            _events.Enqueue(new OutputEvent(kind, fg, bg, text.Substring(i, len)));
            // Only the first chunk carries non-text metadata: a request for a line is one request,
            // however long the location in front of it is, and two of them would open the input
            // line twice.
            if (kind == EventKinds.InputRequested || kind == EventKinds.InputMasked || kind == EventKinds.Title) kind = EventKinds.Output;
        }
        if (text.Length == 0) _events.Enqueue(new OutputEvent(kind, fg, bg, text));
    }

    /// <summary>Removes ANSI escape sequences; the console pane is rich text, not a terminal.</summary>
    private static string StripAnsi(string s)
    {
        if (s.Length == 0 || s.IndexOf('\u001b') < 0) return s;

        var sb = new StringBuilder(s.Length);
        for (int i = 0; i < s.Length; i++)
        {
            char c = s[i];
            if (c != '\u001b' || i + 1 >= s.Length)
            {
                sb.Append(c);
                continue;
            }

            char marker = s[i + 1];
            if (marker != '[' && marker != ']')
            {
                sb.Append(c);
                continue;
            }

            // Scan from the byte after the introducer; the introducer is never a terminator.
            int j = i + 2;
            while (j < s.Length)
            {
                char t = s[j];
                bool terminated = marker == '['
                    ? t >= '@' && t <= '~'
                    : t == '\a' || t == '\u001b';
                if (terminated) break;
                j++;
            }
            i = j; // the loop's ++ steps over the terminator
        }
        return sb.ToString();
    }

    /// <summary>Pops the next pending event, or null when nothing is waiting.</summary>
    public OutputEvent NextEvent()
        => _events.TryDequeue(out var e) ? e : null;
}
