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
/// An earlier revision copied a whole PowerShell install beside the engine on first run; that cost
/// 1100 files and a slow first start and still left every job failing, so it is gone.
/// </summary>
internal static class JobHost
{
    /// <summary>
    /// Returns what the user should be told about background jobs, or an empty string when
    /// there is nothing to say. Never throws: a build without jobs still edits and runs
    /// scripts, and a session that cannot warn about jobs must not fail to start.
    /// </summary>
    public static string Ensure()
    {
        try
        {
            string home = AppContext.BaseDirectory;
            string exe = OperatingSystem.IsWindows() ? "pwsh.exe" : "pwsh";

            if (!File.Exists(Path.Combine(home, exe)))
            {
                // Names the folder rather than a search path: PowerShell starts the job at
                // $PSHome/pwsh and $PSHome cannot be redirected, so a pwsh on PATH - or a distro
                // pwsh - does not make jobs work here. enable-jobs is what puts one in this folder.
                return "Start-Job will not work here: there is no pwsh in the engine's own folder ("
                    + home + "). Run enable-jobs there, or install PowerShell from Microsoft first.";
            }

            // The copied pwsh brings its own runtimeconfig, which says what it needs.
            string rc = Path.Combine(home, "pwsh.runtimeconfig.json");
            if (!File.Exists(rc))
            {
                return "Start-Job will not work here: pwsh is in " + home + " with no "
                    + "pwsh.runtimeconfig.json, so nothing can tell whether its runtime is present. "
                    + "Re-run enable-jobs there.";
            }

            string json = File.ReadAllText(rc);
            if (json.Contains("includedFrameworks"))
            {
                // A self-contained job host carries its own runtime and needs nothing else. Enabling
                // jobs refuses such an install - it would put a runtime loader in this folder, where
                // it breaks the engine - so this is the hand-copied case, and it works.
                return "";
            }

            string major = FrameworkMajor(json);
            if (major == null)
            {
                return "";
            }

            if (!TryFindSharedRuntime(major, out string root))
            {
                return "Start-Job will not work here: pwsh is in " + home + " but no .NET " + major
                    + " runtime can be resolved for it. Install the .NET " + major
                    + " runtime, or re-run enable-jobs from a PowerShell that came with one.";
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

            return "";
        }
        catch (Exception ex)
        {
            return "Could not check whether Start-Job works here: " + ex.Message;
        }
    }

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

