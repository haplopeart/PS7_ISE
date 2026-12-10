using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.Win32.SafeHandles;

/// <summary>
/// Gives native commands somewhere to talk to.
///
/// The protocol rides on the engine's standard output, and a program PowerShell starts inherits
/// exactly that handle. So <c>DISM</c>, <c>MpCmdRun.exe</c>, <c>ipconfig</c> - anything that is
/// not a cmdlet - wrote its report straight into the protocol stream, where the reader did not
/// recognise the lines and dropped them. The command still ran; the user saw nothing, which for
/// a maintenance script is indistinguishable from a failure.
///
/// Before PowerShell starts, the standard handles are pointed at pipes of our own. Stdout and
/// stderr drain onto the protocol as ordinary output and error lines, so native text appears the
/// way it does in a real console, in red where it belongs. Stdin becomes a pipe whose write end
/// is already closed: a command that waits for the keyboard (<c>pause</c>, a tool that prompts)
/// would otherwise read the engine's own command records, swallowing the record meant to stop it
/// or hanging until one turns up. Closed at birth, it reads end-of-input and carries on, which is
/// what a batch job wants.
///
/// Only what children inherit changes. Program had already given .NET's own Console writes to
/// standard error, and a stream keeps the handle it was opened with.
/// </summary>
public static class NativeConsole
{
    private const int STD_INPUT_HANDLE = -10;
    private const int STD_OUTPUT_HANDLE = -11;
    private const int STD_ERROR_HANDLE = -12;

    [StructLayout(LayoutKind.Sequential)]
    private sealed class Inheritable
    {
        public int Length;
        public IntPtr SecurityDescriptor;
        public bool InheritHandle;

        public Inheritable()
        {
            Length = Marshal.SizeOf(typeof(Inheritable));
            SecurityDescriptor = IntPtr.Zero;
            InheritHandle = true;
        }
    }

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool CreatePipe(out IntPtr readHandle, out IntPtr writeHandle,
                                          Inheritable securityAttributes, int size);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool SetStdHandle(int which, IntPtr handle);

    /// <summary>
    /// A pipe whose write end children can inherit. The read end is handed to a pump; the write
    /// end deliberately stays open here, so the pump only sees end-of-input when the process does.
    /// </summary>
    private static IntPtr NewPipe(out IntPtr readHandle)
    {
        if (!CreatePipe(out readHandle, out IntPtr writeHandle, new Inheritable(), 64 * 1024))
        {
            throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
        }
        return writeHandle;
    }

    /// <summary>
    /// Points the three standard handles at private pipes and starts pumping two of them.
    /// Call before any PowerShell exists: handles are inherited when a process is created, so a
    /// command already running would keep the protocol pipe it was born with.
    /// </summary>
    /// <param name="onOutputLine">One line a native program wrote to stdout.</param>
    /// <param name="onErrorLine">One line a native program wrote to stderr.</param>
    /// <returns>
    /// The standard channels as they were before the move, for the protocol to keep. They come
    /// from here rather than from <see cref="Console"/> afterwards, because afterwards is too
    /// late: on POSIX descriptor 1 is the pipe meant for native commands by then, and
    /// <see cref="Console.OpenStandardOutput"/> hands out descriptors rather than the stream it
    /// started with.
    /// </returns>
    public static (Stream Input, Stream Output, Stream Error) Start(
        Action<string> onOutputLine, Action<string> onErrorLine)
    {
        return OperatingSystem.IsWindows()
            ? StartWindows(onOutputLine, onErrorLine)
            : StartPosix(onOutputLine, onErrorLine);
    }

    private static (Stream Input, Stream Output, Stream Error) StartWindows(
        Action<string> onOutputLine, Action<string> onErrorLine)
    {
        // A handle is not a number a child can reuse: opening the protocol's channels here gives
        // it streams that never notice what SetStdHandle does to the process defaults.
        Stream input = Console.OpenStandardInput();
        Stream output = Console.OpenStandardOutput();
        Stream error = Console.OpenStandardError();

        IntPtr stdout = NewPipe(out IntPtr outRead);
        IntPtr stderr = NewPipe(out IntPtr errRead);

        // Stdin is the opposite of the other two: the child gets the *read* end and the write end
        // is closed for good, so a command that waits for the keyboard (pause, a tool that
        // prompts) reads end-of-input at once and carries on. Handing it a write end instead
        // would make that read wait forever on the child's own handle, and handing it the
        // protocol's real stdin would let it swallow the record meant to stop it.
        IntPtr stdinWriter = NewPipe(out IntPtr stdin);
        CloseHandle(stdinWriter);

        if (!SetStdHandle(STD_OUTPUT_HANDLE, stdout) ||
            !SetStdHandle(STD_ERROR_HANDLE, stderr) ||
            !SetStdHandle(STD_INPUT_HANDLE, stdin))
        {
            throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
        }

        Pump(outRead, onOutputLine, "PS7-ISE-NativeOut");
        Pump(errRead, onErrorLine, "PS7-ISE-NativeErr");
        return (input, output, error);
    }

    /// <summary>
    /// The same arrangement built from descriptors. Children inherit descriptors 0, 1 and 2 and
    /// so does .NET's own Console, so the descriptors the process was born with are duplicated
    /// first: that is what keeps the protocol apart from the pipes once the numbers are turned
    /// against them. A child is started with everything above 2 closed, so only what now sits on
    /// 0, 1 and 2 can reach a native command.
    /// </summary>
    private static (Stream Input, Stream Output, Stream Error) StartPosix(
        Action<string> onOutputLine, Action<string> onErrorLine)
    {
        Stream input = FromDescriptor(Dup(0), FileAccess.Read);
        Stream output = FromDescriptor(Dup(1), FileAccess.Write);
        Stream error = FromDescriptor(Dup(2), FileAccess.Write);

        int[] outPipe = NewPipe();
        int[] errPipe = NewPipe();
        int[] inPipe = NewPipe();

        // Same trick as on Windows: the child inherits the read end of stdin and the write end is
        // closed here, so a command that waits for the keyboard sees end-of-input and carries on.
        Close(inPipe[1]);

        Require(Dup2(outPipe[1], 1), "dup2 of stdout");
        Require(Dup2(errPipe[1], 2), "dup2 of stderr");
        Require(Dup2(inPipe[0], 0), "dup2 of stdin");

        Pump(new IntPtr(outPipe[0]), onOutputLine, "PS7-ISE-NativeOut");
        Pump(new IntPtr(errPipe[0]), onErrorLine, "PS7-ISE-NativeErr");
        return (input, output, error);
    }

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool CloseHandle(IntPtr handle);

    // shortcut: macOS names its system library /usr/lib/libSystem.dylib rather than libc, so the
    // POSIX path needs a second set of declarations before a Mac build can be tested against one.
    [DllImport("libc", SetLastError = true)]
    private static extern int pipe(int[] descriptors);

    [DllImport("libc", SetLastError = true)]
    private static extern int dup(int oldDescriptor);

    [DllImport("libc", EntryPoint = "dup2", SetLastError = true)]
    private static extern int Dup2(int oldDescriptor, int newDescriptor);

    [DllImport("libc", SetLastError = true)]
    private static extern int close(int descriptor);

    /// <summary>
    /// A pipe whose write end children can reach. The write end stays open in this process, so
    /// the pump only sees end-of-input when the process does.
    /// </summary>
    private static int[] NewPipe()
    {
        int[] descriptors = new int[2];
        if (pipe(descriptors) != 0)
        {
            throw new IOException("pipe() failed with errno " + Marshal.GetLastWin32Error());
        }
        return descriptors;
    }

    private static int Dup(int descriptor)
    {
        int copy = dup(descriptor);
        if (copy < 0)
        {
            throw new IOException("dup(" + descriptor + ") failed with errno " +
                                  Marshal.GetLastWin32Error());
        }
        return copy;
    }

    private static void Require(int result, string what)
    {
        if (result < 0)
        {
            throw new IOException(what + " failed with errno " + Marshal.GetLastWin32Error());
        }
    }

    private static void Close(int descriptor)
    {
        _ = close(descriptor);
    }

    private static Stream FromDescriptor(int descriptor, FileAccess access)
    {
        return new FileStream(new SafeFileHandle((IntPtr)descriptor, ownsHandle: true), access);
    }

    /// <summary>
    /// Drains one pipe on a thread of its own. A pump that throws must not take the shell with it:
    /// losing native output is bad, losing the prompt is worse, so anything unexpected is written
    /// to standard error, which the front end keeps as a log.
    /// </summary>
    private static void Pump(IntPtr readHandle, Action<string> onLine, string name)
    {
        NativeOutputPump pump = new NativeOutputPump(readHandle, onLine);
        Thread thread = new Thread(() =>
        {
            try
            {
                pump.Run();
            }
            catch (Exception ex)
            {
                Console.Error.WriteLine(name + ": " + ex.Message);
            }
        })
        {
            IsBackground = true,
            Name = name,
        };
        thread.Start();
    }
}
