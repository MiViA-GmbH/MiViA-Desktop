use std::fs::File;
use std::io;
use std::os::windows::io::{AsRawHandle, BorrowedHandle, IntoRawHandle, OwnedHandle};

use tokio::net::windows::named_pipe::NamedPipeServer;

use windows_sys::Win32::Foundation::ERROR_PIPE_CONNECTED;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES,
    PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, GetNamedPipeClientSessionId,
    GetNamedPipeServerProcessId, NAMED_PIPE_MODE, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};

use super::security::create_secured;
use super::{check, wide};

pub const PIPE_INSTANCE_LIMIT: u32 = 16;
const SERVER_MODE: NAMED_PIPE_MODE =
    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
const BUFFER_BYTES: u32 = 512;
const ASYNC_BUFFER_BYTES: u32 = 64 * 1024;

pub fn create_pipe_instance(name: &str, sid: &str, first: bool) -> io::Result<File> {
    let first = if first {
        FILE_FLAG_FIRST_PIPE_INSTANCE
    } else {
        0
    };
    create(name, sid, first, (PIPE_INSTANCE_LIMIT, BUFFER_BYTES)).map(File::from)
}

pub fn create_async_pipe(name: &str, sid: &str) -> io::Result<NamedPipeServer> {
    let flags = FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED;
    let handle = create(name, sid, flags, (1, ASYNC_BUFFER_BYTES))?;
    // SAFETY: the handle is a fresh overlapped pipe instance and its ownership moves here.
    unsafe { NamedPipeServer::from_raw_handle(handle.into_raw_handle()) }
}

fn create(
    name: &str,
    sid: &str,
    flags: FILE_FLAGS_AND_ATTRIBUTES,
    (instances, buffer): (u32, u32),
) -> io::Result<OwnedHandle> {
    let name = wide(name);
    create_secured(&format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)"), |attributes| {
        // SAFETY: the name and the attributes outlive the call.
        unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX | flags,
                SERVER_MODE,
                instances,
                buffer,
                buffer,
                0,
                attributes,
            )
        }
    })
}

pub fn accept_pipe_client(pipe: &File) -> io::Result<()> {
    // SAFETY: the handle is a live synchronous pipe instance and no OVERLAPPED is used.
    let connected = unsafe { ConnectNamedPipe(pipe.as_raw_handle(), std::ptr::null_mut()) };
    let error = io::Error::last_os_error();
    let already = error.raw_os_error() == i32::try_from(ERROR_PIPE_CONNECTED).ok();
    if connected != 0 || already {
        return Ok(());
    }
    Err(error)
}

pub fn pipe_client(pipe: BorrowedHandle<'_>) -> io::Result<(u32, u32)> {
    let (mut pid, mut session) = (0, 0);
    // SAFETY: the handle is borrowed for the calls and the out pointers refer to live locals.
    check(unsafe { GetNamedPipeClientProcessId(pipe.as_raw_handle(), &raw mut pid) })?;
    // SAFETY: as above.
    check(unsafe { GetNamedPipeClientSessionId(pipe.as_raw_handle(), &raw mut session) })?;
    Ok((pid, session))
}

pub fn pipe_server_pid(pipe: BorrowedHandle<'_>) -> io::Result<u32> {
    let mut pid = 0;
    // SAFETY: the handle is borrowed for the call and the out pointer refers to a live local.
    check(unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &raw mut pid) })?;
    Ok(pid)
}

#[cfg(test)]
mod tests {
    use super::{PIPE_REJECT_REMOTE_CLIENTS, SERVER_MODE, create_pipe_instance};

    #[test]
    fn server_rejects_remote_clients() {
        assert_eq!(
            SERVER_MODE & PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_REJECT_REMOTE_CLIENTS
        );
    }

    #[test]
    fn only_one_first_instance_per_name() {
        let sid = crate::current_user_sid().unwrap();
        let name = format!(r"\\.\pipe\mivia-os-test-{}", std::process::id());
        let first = create_pipe_instance(&name, &sid, true).unwrap();
        assert!(create_pipe_instance(&name, &sid, true).is_err());
        let next = create_pipe_instance(&name, &sid, false).unwrap();
        drop((first, next));
    }
}
