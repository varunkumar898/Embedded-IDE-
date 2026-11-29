Add-Type @"
using System;
using System.Runtime.InteropServices;

public class BreakawayLauncher {
    [StructLayout(LayoutKind.Sequential)]
    public struct STARTUPINFO {
        public int cb;
        public string lpReserved;
        public string lpDesktop;
        public string lpTitle;
        public int dwX;
        public int dwY;
        public int dwXSize;
        public int dwYSize;
        public int dwXCountChars;
        public int dwYCountChars;
        public int dwFillAttribute;
        public int dwFlags;
        public short wShowWindow;
        public short cbReserved2;
        public IntPtr lpReserved2;
        public IntPtr hStdInput;
        public IntPtr hStdOutput;
        public IntPtr hStdError;
    }

    [StructLayout(LayoutKind.Sequential)]
    public struct PROCESS_INFORMATION {
        public IntPtr hProcess;
        public IntPtr hThread;
        public int dwProcessId;
        public int dwThreadId;
    }

    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Auto)]
    public static extern bool CreateProcess(
        string lpApplicationName,
        string lpCommandLine,
        IntPtr lpProcessAttributes,
        IntPtr lpThreadAttributes,
        bool bInheritHandles,
        uint dwCreationFlags,
        IntPtr lpEnvironment,
        string lpCurrentDirectory,
        ref STARTUPINFO lpStartupInfo,
        out PROCESS_INFORMATION lpProcessInformation
    );

    [DllImport("kernel32.dll")]
    public static extern bool CloseHandle(IntPtr hObject);

    public const uint CREATE_BREAKAWAY_FROM_JOB = 0x01000000;
    public const uint CREATE_NEW_PROCESS_GROUP = 0x00000200;

    public static int Launch(string appPath, string workingDir) {
        STARTUPINFO si = new STARTUPINFO();
        si.cb = Marshal.SizeOf(si);
        PROCESS_INFORMATION pi = new PROCESS_INFORMATION();
        uint flags = CREATE_BREAKAWAY_FROM_JOB | CREATE_NEW_PROCESS_GROUP;

        bool success = CreateProcess(
            appPath,
            "\"" + appPath + "\"",
            IntPtr.Zero,
            IntPtr.Zero,
            false,
            flags,
            IntPtr.Zero,
            workingDir,
            ref si,
            out pi
        );

        if (!success) {
            int err = Marshal.GetLastWin32Error();
            // If job doesn't allow breakaway (ERROR_ACCESS_DENIED=5), try without breakaway
            flags = CREATE_NEW_PROCESS_GROUP;
            success = CreateProcess(
                appPath,
                "\"" + appPath + "\"",
                IntPtr.Zero,
                IntPtr.Zero,
                false,
                flags,
                IntPtr.Zero,
                workingDir,
                ref si,
                out pi
            );
            if (!success) {
                return -Marshal.GetLastWin32Error();
            }
        }

        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
        return pi.dwProcessId;
    }
}
"@

$exe = "C:\Users\varun\Desktop\Embedded IDE\target\release\embedded-ide-app.exe"
$cwd = "C:\Users\varun\Desktop\Embedded IDE"
$pid = [BreakawayLauncher]::Launch($exe, $cwd)
Write-Host "Launched PID: $pid"
Start-Sleep -Seconds 2
$p = Get-Process -Id $pid -ErrorAction SilentlyContinue
Write-Host "Process running: $($p -ne $null)"
