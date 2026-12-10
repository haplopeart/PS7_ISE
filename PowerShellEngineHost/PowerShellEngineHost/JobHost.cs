using System;
using System.IO;
using System.Text.RegularExpressions;

/// <summary>
/// Decides whether Start-Job can work in this build, and says so when it cannot.
///
/// A background job is a second PowerShell process, and PowerShell starts it at
/// <c>$PSHome\pwsh.exe</c>. <c>$PSHome</c> is derived from the folder holding this engine and
/// PowerShell keeps it read-only - assigning to it throws - so the job's location is not something
/// a host can choose.
///
/// This application ships the PowerShell SDK libraries it hosts and does not redistribute
/// Microsoft's PowerShell application, so a published folder has no <c>pwsh</c> under any name and
/// every job would fail. The gap is closed by <c>enable-jobs</c>, shipped next to the executable: it
/// fills in the job host's own files - four hundred or so, the ones this folder does not already
/// have - out of the PowerShell the user installed from Microsoft, and proves the result by running a
/// job. Existing files are never replaced, so the engine keeps the assemblies this build was
/// published against. That copy is the user's own installation under Microsoft's licence, which is
/// why it is theirs to run rather than something this build carries.
///
/// A copied <c>pwsh</c> from Microsoft's own package is a framework-dependent program, so it needs a
/// shared .NET runtime of the major version it was built for. A self-contained build carrying its own
/// runtime beside it does <em>not</em> serve the job host: an application folder's <c>coreclr</c> is
/// not a shared framework, and the job's apphost will not use it. Measured, not theorised - a
/// framework-dependent pwsh copied into a payload that carries a runtime failed to start until a
/// machine-wide install of the right major version was present. Where that install is found in a
/// non-standard place, this class points <c>DOTNET_ROOT</c> at it, because the apphost of a child
/// process has no other way to learn about it.
///
/// What <see cref="Ensure"/> returns is an <em>offer</em> rather than a sentence: the reason jobs do
/// not work, the command that fixes it, and whether this process may run it. Whether it may is decided
/// by writing a file, because the installed layouts - <c>C:\Program Files</c>, <c>/opt/ps7ise</c>, an
/// AppImage's squashfs mount - are all readable and none of them writable, so a run would fail exactly
/// where most users are. Nothing here remembers that the offer was made: the state that matters is
/// re-derived from the folder at every launch, so <c>enable-jobs -Disable</c>, an uninstalled
/// PowerShell or an update over the copied files cannot leave a stale "already done" behind.
///
/// An earlier revision copied a whole PowerShell install beside the engine on first run; that cost
/// 1100 files and a slow first start and still left every job failing, so it is gone.
/// </summary>
internal static class JobHost
{
    /// <summary>
    /// What the front end needs to <em>offer</em> rather than merely mention: why jobs will not run,
    /// the one command that fixes it, and whether this process may run that command itself.
    /// </summary>
    internal readonly struct Status
    {
        public Status(string notice, string command, bool canRun)
        {
            Notice = notice;
            Command = command;
            CanRun = canRun;
        }

        /// <summary>Why jobs do not work here, in the user's terms.</summary>
        public string Notice { get; }

        /// <summary>
        /// The command that fixes it, spelled out for this folder. It is a PowerShell script run in
        /// the engine's own runspace, so it needs no <c>pwsh</c> - which is the reason the offer can
        /// run it at all, given this payload deliberately carries none.
        /// </summary>
        public string Command { get; }

        /// <summary>
        /// False when the folder cannot be written to, which is the installed case: under
        /// <c>C:\Program Files</c>, <c>/opt/ps7ise</c> or an AppImage's read-only mount. The front end
        /// then hands over the command instead of running it, because a button that is certain to
        /// fail is worse than a line to paste in a terminal that has the permissions.
        /// </summary>
        public bool CanRun { get; }
    }

    /// <summary>
    /// Returns what the user should be offered about background jobs, or null when there is nothing
    /// to offer. Never throws: a build without jobs still edits and runs scripts, and a session that
    /// cannot warn about jobs must not fail to start.
    /// </summary>
    public static Status? Ensure()
    {
        try
        {
            string home = AppContext.BaseDirectory;
            string exe = OperatingSystem.IsWindows() ? "pwsh.exe" : "pwsh";
            // Asking the folder rather than the OS: what matters is whether a write succeeds, and a
            // read-only mount, an installed directory and a full disk all say no in ways that no
            // single attribute would report.
            bool writable = IsWritable(home);

            if (!File.Exists(Path.Combine(home, exe)))
            {
                // Names the folder rather than a search path: PowerShell starts the job at
                // $PSHome/pwsh and $PSHome cannot be redirected - Start-Job has no parameter and
                // $PSHome has no setter - so a pwsh on PATH, or a distro pwsh, does not make jobs
                // work here. enable-jobs is what puts one in the folder the engine actually runs from.
                string where = !writable && InsideAppImage()
                    ? " This is an AppImage: its payload is mounted read-only, so the command copies it "
                        + "to " + PerUserCopyHint() + " and enables jobs there - run PS7 ISE from that "
                        + "folder afterwards, or install the .deb or .rpm instead."
                    : !writable
                        ? OperatingSystem.IsWindows()
                            ? " This folder is not writable by you, so copy the command and run it in a "
                                + "PowerShell started as administrator."
                            : " This folder is not writable by you, so copy the command and run it in a "
                                + "terminal - it uses sudo to write."
                        : "";
                return new Status(
                    "Start-Job will not work here: there is no pwsh in the engine's own folder ("
                        + home + "). Run enable-jobs there, or install PowerShell from Microsoft first."
                        + where,
                    EnableCommand(home, writable), writable);
            }

            // The copied pwsh brings its own runtimeconfig, which says what it needs.
            string rc = Path.Combine(home, "pwsh.runtimeconfig.json");
            if (!File.Exists(rc))
            {
                return new Status(
                    "Start-Job will not work here: pwsh is in " + home + " with no "
                        + "pwsh.runtimeconfig.json, so nothing can tell whether its runtime is present. "
                        + "Re-run enable-jobs there.",
                    EnableCommand(home, writable), writable);
            }

            string json = File.ReadAllText(rc);
            if (json.Contains("includedFrameworks"))
            {
                // A self-contained job host carries its own runtime and needs nothing else. Enabling
                // jobs refuses such an install - it would put a runtime loader in this folder, where
                // it breaks the engine - so this is the hand-copied case, and it works.
                return null;
            }

            string major = FrameworkMajor(json);
            if (major == null)
            {
                return null;
            }

            if (!TryFindSharedRuntime(major, out string root))
            {
                return new Status(
                    "Start-Job will not work here: pwsh is in " + home + " but no .NET " + major
                        + " runtime can be resolved for it. Install the .NET " + major
                        + " runtime, or re-run enable-jobs from a PowerShell that came with one.",
                    EnableCommand(home, writable), writable);
            }

            // The job host is a framework-dependent program, so its apphost looks for the runtime in
            // DOTNET_ROOT and in the system's standard install directory. A runtime found in a
            // location only this code knows about - ~/.dotnet from dotnet-install.sh, say - is
            // therefore invisible to it unless this process says where it is. Setting the variable
            // here reaches every child the engine starts, which is what a job is, and it removes the
            // split where jobs work from a terminal (whose shell exported DOTNET_ROOT) and fail from
            // a desktop launcher (whose did not). A user who set DOTNET_ROOT keeps theirs.
            if (string.IsNullOrEmpty(Environment.GetEnvironmentVariable("DOTNET_ROOT")))
            {
                Environment.SetEnvironmentVariable("DOTNET_ROOT", root);
            }

            return null;
        }
        catch (Exception ex)
        {
            return new Status("Could not check whether Start-Job works here: " + ex.Message, string.Empty, false);
        }
    }

    /// <summary>
    /// The command to offer. Three shapes, because who runs it differs. While the folder is writable the
    /// offer runs in the engine's own runspace, so it is PowerShell calling the <c>.ps1</c> - which needs
    /// no <c>pwsh</c>, and that is the only reason it can run at all given this payload carries none. The
    /// same command is what a Windows user pastes into an elevated PowerShell, because the only thing
    /// missing there is the permission, and an elevation prompt cannot be raised from a runspace that is
    /// itself inside the application being fixed. Everywhere else a paste goes to a shell, so the command
    /// is spelled for that shell: <c>sudo</c> and the <c>.sh</c>. An AppImage can take neither, because its
    /// payload is a squashfs that no permission writes to, so its command moves it somewhere it can.
    /// </summary>
    private static string EnableCommand(string home, bool writable)
    {
        string dir = home.TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
        string sep = OperatingSystem.IsWindows() ? "\\" : "/";

        if (writable || OperatingSystem.IsWindows())
        {
            return "& '" + dir + sep + "enable-jobs.ps1'";
        }

        if (InsideAppImage())
        {
            // The folder's own name, so a test build's copy is named apart from a release's, the same way
            // the packages are.
            string name = new DirectoryInfo(home).Name;
            return "cp -a '" + dir + "' \"$HOME/.local/share/" + name + "\" && "
                + "\"$HOME/.local/share/" + name + sep + "enable-jobs.sh\"";
        }

        return "sudo '" + dir + sep + "enable-jobs.sh'";
    }

    /// <summary>
    /// Where an AppImage's copy-out command puts the payload. <c>.local/share</c> rather than a dot folder
    /// because it is a real install the user runs from, and it is where the XDG rules say a per-user
    /// program belongs.
    /// </summary>
    private static string PerUserCopyHint() =>
        "$HOME/.local/share/" + new DirectoryInfo(AppContext.BaseDirectory).Name;

    /// <summary>
    /// Whether a file can actually be created and removed in <paramref name="dir"/>. A probe rather
    /// than an ACL query because the answers that matter are the ones a write gives: an AppImage's
    /// squashfs mount (<c>/tmp/.mount_*</c>) is readable and executable and refuses writes, which is
    /// why enabling jobs there needs <c>--appimage-extract</c> or a package install instead.
    /// </summary>
    private static bool IsWritable(string dir)
    {
        try
        {
            string probe = Path.Combine(dir, ".ps7ise-writable-" + Guid.NewGuid().ToString("N"));
            using (File.Open(probe, FileMode.CreateNew))
            {
            }
            File.Delete(probe);
            return true;
        }
        catch (Exception)
        {
            // Read-only, no permission, or the folder is gone: either way, nothing can be copied in.
            return false;
        }
    }

    /// <summary>
    /// Set when this payload is running from inside an AppImage: the runtime exports the folder it
    /// mounted the squashfs at. The name is the format's own (<c>APPDIR</c>), so this asks the
    /// format rather than guessing from a path that a user could have copied the payload to.
    /// </summary>
    private static bool InsideAppImage() =>
        !string.IsNullOrEmpty(Environment.GetEnvironmentVariable("APPDIR"));

    /// <summary>
    /// The major version of the framework the job host asks for, or null when the file does not say
    /// in a shape recognised here. A framework-dependent pwsh names a version like 10.0.0, and .NET
    /// rolls forward within the major, never across it.
    /// </summary>
    private static string FrameworkMajor(string runtimeConfigJson)
    {
        Match m = Regex.Match(runtimeConfigJson, "\"version\"\\s*:\\s*\"(\\d+)[.0-9]*\"");
        return m.Success ? m.Groups[1].Value : null;
    }

    /// <summary>
    /// Finds a shared .NET install of this major version and returns its root. The layout is the same
    /// everywhere (<c>&lt;root&gt;/shared/Microsoft.NETCore.App/&lt;version&gt;</c>), so the candidates
    /// are tried as a list and the ones that are not this platform simply do not exist. DOTNET_ROOT
    /// first, because a user who set it means it.
    /// </summary>
    private static bool TryFindSharedRuntime(string major, out string root)
    {
        string fromEnv = Environment.GetEnvironmentVariable("DOTNET_ROOT");
        string[] roots = string.IsNullOrEmpty(fromEnv)
            ? new[]
            {
                @"C:\Program Files\dotnet",
                @"C:\Program Files (x86)\dotnet",
                "/usr/share/dotnet",
                "/usr/lib/dotnet",
                "/usr/local/share/dotnet",
                "/opt/homebrew/share/dotnet",
                Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".dotnet"),
            }
            : new[] { fromEnv, @"C:\Program Files\dotnet", "/usr/share/dotnet", "/usr/lib/dotnet" };

        foreach (string candidate in roots)
        {
            try
            {
                string shared = Path.Combine(candidate, "shared", "Microsoft.NETCore.App");
                if (!Directory.Exists(shared))
                {
                    continue;
                }

                foreach (string dir in Directory.GetDirectories(shared))
                {
                    // "10.0.16", and the odd "10.0.0-servicing" - the major is what comes first.
                    string name = Path.GetFileName(dir);
                    if (name.StartsWith(major + ".", StringComparison.Ordinal) || name == major)
                    {
                        root = candidate;
                        return true;
                    }
                }
            }
            catch (Exception)
            {
                // An unreadable candidate is not an answer; the next one may be. This whole check
                // is a courtesy message, so it must never be the reason a session fails.
            }
        }

        root = null;
        return false;
    }
}

