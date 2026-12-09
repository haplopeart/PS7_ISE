using System;
using System.IO;

/// <summary>
/// Decides whether Start-Job can work in this build, and says so when it cannot.
///
/// A background job is a second PowerShell process, and PowerShell starts it at
/// <c>$PSHome\pwsh.exe</c>. <c>$PSHome</c> is derived from the folder holding this engine and
/// PowerShell keeps it read-only - assigning to it throws - so the job's location is not
/// something a host can choose.
///
/// The SDK package does not ship a job host at all: <c>dotnet publish</c> of this project produces
/// <c>PowerShellEngineHost.exe</c> and the SDK's libraries, and no <c>pwsh</c> under any name, so a
/// published layout has nothing for a job to start and this says so at every launch. A self-contained
/// build (<c>build.ps1 -SelfContained</c>, which is what the installer ships and what Linux and macOS
/// default to) does at least carry <c>coreclr.dll</c>, so a pwsh copied into this folder by hand from a
/// real PowerShell 7 install can find a runtime; nothing else in the application needs it. An earlier
/// revision copied a whole PowerShell install beside the engine on first run; that cost 1100 files and
/// a slow first start and still left every job failing, so it is gone.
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

            if (!File.Exists(Path.Combine(home, "pwsh.exe")))
            {
                // Names the folder rather than a search path: PowerShell starts the job at
                // $PSHome\pwsh.exe and $PSHome cannot be redirected, so a pwsh on PATH - or a
                // distro pwsh - does not make jobs work here.
                return "Start-Job will not work here: there is no pwsh in the engine's own folder ("
                    + home + "), and a background job is a second PowerShell process.";
            }

            // pwsh.exe is a self-contained apphost, so coreclr.dll beside it is what tells us
            // the job can actually start. hostfxr.dll and hostpolicy.dll come with it: the job
            // asks for them in its own folder rather than in the machine-wide runtime.
            if (File.Exists(Path.Combine(home, "coreclr.dll")))
            {
                return "";
            }

            return "Start-Job will not work here: pwsh.exe carries its own .NET runtime and "
                + "this build has none beside it. The installer ships a build that does; a "
                + "folder built without -SelfContained cannot run background jobs.";
        }
        catch (Exception ex)
        {
            return "Could not check whether Start-Job works here: " + ex.Message;
        }
    }
}
