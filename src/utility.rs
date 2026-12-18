use std::{
    os::windows::io::AsRawHandle,
    process::{Child, Command},
    thread::JoinHandle,
};

use windows::{
    Win32::{
        Foundation::{HANDLE, HWND},
        System::Threading::{GetExitCodeProcess, SetEvent},
    },
    core::Result,
};

use crate::{
    handle::{Handle, duplicate_handle},
    process::{create_event, post_message},
    wait::{WaitResult, wait_for_multiple_objects},
};

pub struct UtilityWait {
    _utility_process: Child,
    cancel_handle: Handle,
    join_handle: JoinHandle<Result<Option<u32>>>,
}

impl UtilityWait {
    pub fn new(
        utility_name: &str,
        utility_args: &[&str],
        message_window: HWND,
        message: u32,
    ) -> Result<Self> {
        let mut command = Command::new(utility_name);
        if !utility_args.is_empty() {
            command.args(utility_args);
        }
        let child = command.spawn().unwrap();

        let child_handle = Handle::attach(duplicate_handle(HANDLE(child.as_raw_handle())));

        let cancel_handle = create_event(false)?;

        let join_handle = std::thread::spawn({
            let cancel_handle = cancel_handle.clone();
            let message_window_raw = message_window.0 as isize;
            move || -> Result<Option<u32>> {
                let handles = &[child_handle.as_raw(), cancel_handle.as_raw()];
                let wait_result = wait_for_multiple_objects(handles, false, None, false);
                let window_handle = HWND(message_window_raw as *mut _);
                let mut exit_code = None;
                match wait_result {
                    WaitResult::Failed(error) => {
                        let _ = post_message(window_handle, message);
                        return Err(error);
                    }
                    WaitResult::Signaled(index) => {
                        let _ = post_message(window_handle, message);
                        if index == 0 {
                            let code = unsafe {
                                let mut exit_code = 0;
                                GetExitCodeProcess(child_handle.as_raw(), &mut exit_code)?;
                                exit_code
                            };
                            exit_code = Some(code);
                        }
                    }
                    _ => {
                        // In this case, we don't care which one was signaled or abandoned
                        let _ = post_message(window_handle, message);
                    }
                };

                Ok(exit_code)
            }
        });

        Ok(UtilityWait {
            _utility_process: child,
            cancel_handle,
            join_handle,
        })
    }

    pub fn join(self) -> Result<Option<u32>> {
        unsafe {
            SetEvent(self.cancel_handle.as_raw())?;
        }
        let exit_code = self.join_handle.join().expect("Failed to join thread!")?;
        Ok(exit_code)
    }
}
