use anyhow::Result;
#[derive(Debug, Clone, Copy, Default)]
pub struct MemoryTelemetryMb { pub system_total_mb: u64, pub system_available_mb: u64, pub job_peak_commit_mb: u64 }
#[cfg(windows)]
pub struct SafeJobGuard { handle: windows::Win32::Foundation::HANDLE }
#[cfg(windows)]
impl SafeJobGuard {
    pub fn new_for_game() -> Result<Self> {
        use std::mem::size_of;
        use windows::Win32::System::JobObjects::{CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE};
        let handle = unsafe { CreateJobObjectW(None, None) }?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        unsafe { SetInformationJobObject(handle, JobObjectExtendedLimitInformation, (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(), size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32)?; }
        Ok(Self { handle })
    }
    pub fn assign_pid(&self, pid: u32) -> Result<()> {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::JobObjects::AssignProcessToJobObject;
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};
        let ph = unsafe { OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid) }?;
        let res = unsafe { AssignProcessToJobObject(self.handle, ph) };
        unsafe { let _ = CloseHandle(ph); }
        res?;
        Ok(())
    }
    pub fn query_telemetry(&self) -> MemoryTelemetryMb {
        use std::mem::size_of;
        use windows::Win32::System::JobObjects::{JobObjectExtendedLimitInformation, QueryInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION};
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut mem = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let _ = unsafe { GlobalMemoryStatusEx(&mut mem) };
        let (mut ji, mut rl) = (JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default(), 0u32);
        let ok = unsafe { QueryInformationJobObject(Some(self.handle), JobObjectExtendedLimitInformation, (&mut ji as *mut JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(), size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32, Some(&mut rl)) };
        MemoryTelemetryMb { system_total_mb: mem.ullTotalPhys / (1024 * 1024), system_available_mb: mem.ullAvailPhys / (1024 * 1024), job_peak_commit_mb: if ok.is_ok() { (ji.PeakJobMemoryUsed as u64) / (1024 * 1024) } else { 0 } }
    }
}
#[cfg(windows)]
impl Drop for SafeJobGuard { fn drop(&mut self) { unsafe { let _ = windows::Win32::Foundation::CloseHandle(self.handle); } } }
#[cfg(not(windows))]
pub struct SafeJobGuard;
#[cfg(not(windows))]
impl SafeJobGuard {
    pub fn new_for_game() -> Result<Self> { Ok(Self) }
    pub fn assign_pid(&self, _pid: u32) -> Result<()> { Ok(()) }
    pub fn query_telemetry(&self) -> MemoryTelemetryMb { MemoryTelemetryMb::default() }
}
