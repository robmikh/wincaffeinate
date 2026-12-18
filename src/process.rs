use std::thread::JoinHandle;

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Threading::{CreateEventW, OpenProcess, PROCESS_ACCESS_RIGHTS, SetEvent},
        UI::WindowsAndMessaging::PostMessageW,
    },
    core::Result,
};

use crate::{
    handle::Handle,
    wait::{WaitResult, wait_for_multiple_objects},
};

// TODO: Why is this missing from the windows crate?
const SYNCHRONIZE: PROCESS_ACCESS_RIGHTS = PROCESS_ACCESS_RIGHTS(0x00100000);

pub struct ProcessWait {
    _process_handle: Handle,
    cancel_handle: Handle,
    join_handle: JoinHandle<Result<()>>,
}

impl ProcessWait {
    pub fn new(pid: u32, message_window: HWND, message: u32) -> Result<Self> {
        // If the process doesn't exist, the original cafeinate immediately signals.
        let process_handle = if let Ok(process_handle) = open_process(pid) {
            process_handle
        } else {
            create_event(true)?
        };

        let cancel_handle = create_event(false)?;

        let join_handle = std::thread::spawn({
            let process_handle = process_handle.clone();
            let cancel_handle = cancel_handle.clone();
            let message_window_raw = message_window.0 as isize;
            move || -> Result<()> {
                let handles = &[process_handle.as_raw(), cancel_handle.as_raw()];
                let wait_result = wait_for_multiple_objects(handles, false, None, false);
                let window_handle = HWND(message_window_raw as *mut _);
                match wait_result {
                    WaitResult::Failed(error) => {
                        let _ = post_message(window_handle, message);
                        return Err(error);
                    }
                    _ => {
                        // In this case, we don't care which one was signaled or abandoned
                        let _ = post_message(window_handle, message);
                    }
                }

                Ok(())
            }
        });

        Ok(ProcessWait {
            _process_handle: process_handle,
            cancel_handle,
            join_handle,
        })
    }

    pub fn join(self) -> Result<()> {
        unsafe {
            SetEvent(self.cancel_handle.as_raw())?;
        }
        self.join_handle.join().expect("Failed to join thread!")?;
        Ok(())
    }
}

fn open_process(pid: u32) -> Result<Handle> {
    let handle = unsafe { OpenProcess(SYNCHRONIZE, false, pid)? };
    Ok(Handle::attach(handle))
}

pub fn create_event(initial_state: bool) -> Result<Handle> {
    let handle = unsafe { CreateEventW(None, true, initial_state, None)? };
    Ok(Handle::attach(handle))
}

pub fn post_message(window: HWND, message: u32) -> Result<()> {
    unsafe { PostMessageW(Some(window), message, WPARAM(0), LPARAM(0)) }
}
