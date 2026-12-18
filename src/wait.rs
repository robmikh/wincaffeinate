use std::time::Duration;

use windows::{
    Win32::{
        Foundation::{
            HANDLE, WAIT_ABANDONED_0, WAIT_EVENT, WAIT_FAILED, WAIT_IO_COMPLETION, WAIT_OBJECT_0,
            WAIT_TIMEOUT,
        },
        System::Threading::{INFINITE, WaitForMultipleObjectsEx},
    },
    core::Error,
};

#[allow(dead_code)]
pub enum WaitResult {
    Failed(Error),
    IOCompletion,
    Timeout,
    Abandoned(usize),
    Signaled(usize),
    Unknown(WAIT_EVENT),
}

pub fn wait_for_multiple_objects(
    handles: &[HANDLE],
    wait_all: bool,
    timeout: Option<Duration>,
    alertable: bool,
) -> WaitResult {
    let timeout = if let Some(timeout) = timeout {
        timeout.as_millis() as u32
    } else {
        INFINITE
    };

    let wait_result = unsafe { WaitForMultipleObjectsEx(handles, wait_all, timeout, alertable) };

    match wait_result {
        WAIT_FAILED => WaitResult::Failed(Error::from_thread()),
        WAIT_IO_COMPLETION => WaitResult::IOCompletion,
        WAIT_TIMEOUT => WaitResult::Timeout,
        _ if wait_result.0 >= WAIT_ABANDONED_0.0
            && wait_result.0 < WAIT_ABANDONED_0.0 + handles.len() as u32 =>
        {
            let index = wait_result.0 - WAIT_ABANDONED_0.0;
            WaitResult::Abandoned(index as usize)
        }
        // WAIT_OBJECT_0 is 0, so a u32 will always be >= 0
        _ if wait_result.0 < WAIT_OBJECT_0.0 + handles.len() as u32 => {
            let index = wait_result.0 - WAIT_OBJECT_0.0;
            WaitResult::Signaled(index as usize)
        }
        _ => WaitResult::Unknown(wait_result),
    }
}
