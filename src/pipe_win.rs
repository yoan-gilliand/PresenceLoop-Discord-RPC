//! Discord's named pipe on Windows.
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::IO::*;

pub enum Got<'a> {
    Data(&'a [u8]),
    Nothing,
    Closed,
}

/// Lets other threads interrupt a wait. The event lives until the process ends.
pub struct Wake(usize);
impl Wake {
    pub fn new() -> Option<Wake> {
        // SAFETY: plain auto-reset event.
        let h = unsafe { CreateEventW(null(), 0, 0, null()) };
        (!h.is_null()).then_some(Wake(h as usize))
    }
    pub fn signal(&self) {
        // SAFETY: the event is valid for the life of the process.
        unsafe { SetEvent(self.0 as HANDLE) };
    }
    pub fn sleep(&self, ms: Option<u32>) {
        // SAFETY: as above.
        unsafe { WaitForSingleObject(self.0 as HANDLE, ms.unwrap_or(INFINITE)) };
    }
}

/// Owns a Win32 handle.
struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: we own the handle and close it exactly once.
        unsafe { CloseHandle(self.0) };
    }
}

/// An open pipe with at most one read in flight. The buffer and OVERLAPPED are boxed so their
/// addresses stay fixed, and Drop waits for Windows to let go of them before they are freed.
pub struct Pipe {
    file: Handle,
    event: Handle,
    write_event: Handle,
    buf: Box<[u8; 4096]>,
    ov: Box<OVERLAPPED>,
    pending: bool,
}

impl Pipe {
    pub fn open(which: usize) -> Option<Pipe> {
        let mut skip = which.saturating_sub(1);
        for n in 0..10 {
            let name: Vec<u16> = format!("\\\\.\\pipe\\discord-ipc-{n}\0").encode_utf16().collect();
            // SQOS identification: whoever owns the pipe cannot act with our Windows account.
            let mut h = INVALID_HANDLE_VALUE;
            for _ in 0..10 {
                // SAFETY: `name` is NUL-terminated and outlives the call.
                h = unsafe {
                    CreateFileW(name.as_ptr(), GENERIC_READ | GENERIC_WRITE, 0, null(), OPEN_EXISTING,
                        FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION, null_mut())
                };
                // Busy only means that Discord is still answering someone else, maybe another line of ours.
                // SAFETY: reads this thread's last error.
                if h != INVALID_HANDLE_VALUE || unsafe { GetLastError() } != ERROR_PIPE_BUSY {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            if h == INVALID_HANDLE_VALUE {
                continue;
            }
            let file = Handle(h);
            if skip > 0 {
                skip -= 1;
                continue;
            }
            // SAFETY: plain manual-reset events.
            let (e, w) = unsafe { (CreateEventW(null(), 1, 0, null()), CreateEventW(null(), 1, 0, null())) };
            if e.is_null() || w.is_null() {
                return None;
            }
            // SAFETY: OVERLAPPED is plain data for which zero is the documented initial state.
            let ov = Box::new(unsafe { std::mem::zeroed() });
            return Some(Pipe { file, event: Handle(e), write_event: Handle(w), buf: Box::new([0; 4096]), ov, pending: false });
        }
        None
    }

    /// Sleeps until Discord says something, `wake` is signalled or the time is up.
    pub fn wait(&mut self, wake: &Wake, ms: Option<u32>) -> Got<'_> {
        if !self.begin_read() {
            return Got::Closed;
        }
        let handles = [self.event.0, wake.0 as HANDLE];
        // SAFETY: both handles are valid for the duration of the wait.
        match unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, ms.unwrap_or(INFINITE)) } {
            WAIT_OBJECT_0 => self.end_read().map_or(Got::Closed, Got::Data),
            WAIT_FAILED => Got::Closed,
            _ => Got::Nothing,
        }
    }

    /// Starts a read if none is running; its completion signals `event`.
    fn begin_read(&mut self) -> bool {
        if self.pending {
            return true;
        }
        // SAFETY: buffer and OVERLAPPED are heap-pinned and kept alive until completion (see Drop).
        unsafe {
            *self.ov = std::mem::zeroed();
            self.ov.hEvent = self.event.0;
            let ok = ReadFile(self.file.0, self.buf.as_mut_ptr(), self.buf.len() as u32, null_mut(), &mut *self.ov);
            self.pending = ok != 0 || GetLastError() == ERROR_IO_PENDING;
        }
        self.pending
    }

    fn end_read(&mut self) -> Option<&[u8]> {
        let mut n = 0;
        // SAFETY: only called when `pending`, with the same OVERLAPPED as begin_read.
        let ok = unsafe { GetOverlappedResult(self.file.0, &*self.ov, &mut n, 1) };
        self.pending = false;
        (ok != 0 && n > 0).then(|| &self.buf[..(n as usize).min(4096)])
    }

    pub fn write(&self, op: u32, body: &str) -> bool {
        let mut b = Vec::with_capacity(8 + body.len());
        b.extend_from_slice(&op.to_le_bytes());
        b.extend_from_slice(&(body.len() as u32).to_le_bytes());
        b.extend_from_slice(body.as_bytes());
        // SAFETY: `b` and `ov` outlive the operation: we always wait for it to finish or be cancelled.
        unsafe {
            let mut ov: OVERLAPPED = std::mem::zeroed();
            ov.hEvent = self.write_event.0;
            let mut n = 0;
            if WriteFile(self.file.0, b.as_ptr(), b.len() as u32, null_mut(), &mut ov) == 0 {
                if GetLastError() != ERROR_IO_PENDING {
                    return false;
                }
                if WaitForSingleObject(self.write_event.0, 5000) != WAIT_OBJECT_0 {
                    CancelIoEx(self.file.0, &ov);
                }
            }
            GetOverlappedResult(self.file.0, &ov, &mut n, 1) != 0 && n as usize == b.len()
        }
    }
}
impl Drop for Pipe {
    fn drop(&mut self) {
        if self.pending {
            let mut n = 0;
            // SAFETY: cancels our own read and waits, so the kernel no longer touches the buffers.
            unsafe {
                CancelIoEx(self.file.0, &*self.ov);
                GetOverlappedResult(self.file.0, &*self.ov, &mut n, 1);
            }
        }
    }
}
