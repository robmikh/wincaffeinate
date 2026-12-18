use std::sync::atomic::{AtomicIsize, Ordering};

use clap::Parser;
use windows::{
    Win32::{
        Foundation::{FALSE, HWND, LPARAM, TRUE, WAIT_FAILED, WPARAM},
        System::{
            Console::{CTRL_C_EVENT, SetConsoleCtrlHandler},
            Power::{
                ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
            },
            Threading::{
                CreateEventW, INFINITE, OpenProcess, PROCESS_ACCESS_RIGHTS, SetEvent,
                WaitForMultipleObjectsEx,
            },
        },
        UI::WindowsAndMessaging::{
            DispatchMessageW, GetMessageW, HWND_MESSAGE, KillTimer, MSG, PostMessageW,
            PostQuitMessage, SetParent, SetTimer, TranslateMessage, WM_TIMER, WM_USER,
        },
    },
    core::{BOOL, Result},
};
use windows_window::Window;

use crate::{cli::CliArgs, handle::Handle};

mod cli;
mod handle;

static MESSAGE_WINDOW_HANDLE: AtomicIsize = AtomicIsize::new(0);
const WM_SHOULDQUIT: u32 = WM_USER + 1;
const TIMER_ID: usize = 27;

// TODO: Why is this missing from the windows crate?
const SYNCHRONIZE: PROCESS_ACCESS_RIGHTS = PROCESS_ACCESS_RIGHTS(0x00100000);

fn main() -> Result<()> {
    let args = CliArgs::parse();

    let flags = {
        let mut flags = ES_CONTINUOUS;

        if args.display {
            flags |= ES_DISPLAY_REQUIRED;
        }

        if args.idle {
            flags |= ES_SYSTEM_REQUIRED;
        }

        flags
    };

    // We need to create a message-only window.
    let window = Window::new("caffeinate")
        .style(0)
        .ex_style(0)
        .no_redirection_bitmap()
        .client_size(0, 0)
        .visible(false)
        .on_message({
            move |_hwnd, message, _wparam, _lparam| {
                match message {
                    WM_SHOULDQUIT | WM_TIMER => unsafe {
                        PostQuitMessage(0);
                    },
                    _ => {}
                }
                None
            }
        })
        .create()?;
    let window_handle = HWND(window.hwnd());
    // WindowBuilder doesn't have a way to specify a parent, so we need
    // to manually reparent our window.
    unsafe {
        SetParent(window_handle, Some(HWND_MESSAGE))?;
    }

    // Store the window handle somewhere the ctrl handler can access it.
    MESSAGE_WINDOW_HANDLE
        .compare_exchange(
            0,
            window_handle.0 as isize,
            Ordering::SeqCst,
            Ordering::SeqCst,
        )
        .expect("Couldn't save the message window handle!");

    unsafe {
        SetThreadExecutionState(flags);
    }

    unsafe {
        SetConsoleCtrlHandler(Some(ctrl_handler), true)?;
    }

    let timer = if let Some(timeout_seconds) = args.timeout {
        let timer =
            unsafe { SetTimer(Some(window_handle), TIMER_ID, timeout_seconds * 1000, None) };
        if timer == 0 {
            return Err(windows::core::Error::from_thread());
        }
        Some(TIMER_ID)
    } else {
        None
    };

    // Setup process wait
    let process_wait = if let Some(pid) = args.wait {
        let process_handle = unsafe {
            let handle = OpenProcess(SYNCHRONIZE, false, pid)?;
            Handle::attach(handle)
        };
        let cancel_handle = unsafe {
            let handle = CreateEventW(None, true, false, None)?;
            Handle::attach(handle)
        };
        let join_handle = std::thread::spawn({
            let process_handle = process_handle.clone();
            let cancel_handle = cancel_handle.clone();
            move || -> Result<()> {
                let handles = &[process_handle.as_raw(), cancel_handle.as_raw()];
                let wait_result =
                    unsafe { WaitForMultipleObjectsEx(handles, false, INFINITE, false) };
                let signal_quit = || {
                    let window_handle = MESSAGE_WINDOW_HANDLE.load(Ordering::SeqCst);
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(window_handle as *mut _)),
                            WM_SHOULDQUIT,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                };
                match wait_result {
                    WAIT_FAILED => {
                        signal_quit();
                        return Err(windows::core::Error::from_thread());
                    }
                    _ => {
                        // In this case, we don't care which one was signaled or abandoned
                        signal_quit();
                    }
                }

                Ok(())
            }
        });
        Some((process_handle, cancel_handle, join_handle))
    } else {
        None
    };

    let mut message = MSG::default();
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).into() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    unsafe {
        SetThreadExecutionState(ES_CONTINUOUS);
    }

    if let Some(timer) = timer {
        unsafe {
            KillTimer(Some(window_handle), timer)?;
        }
    }

    // Tear down process wait
    if let Some((_process_handle, cancel_handle, join_handle)) = process_wait {
        unsafe {
            SetEvent(cancel_handle.as_raw())?;
        }
        join_handle.join().expect("Failed to join thread!")?;
    }

    Ok(())
}

extern "system" fn ctrl_handler(ctrl_ty: u32) -> BOOL {
    match ctrl_ty {
        CTRL_C_EVENT => {
            unsafe {
                let window_handle = MESSAGE_WINDOW_HANDLE.load(Ordering::SeqCst);
                if window_handle == 0 {
                    // Something is wrong
                    panic!("We should have a message-only window!");
                }
                if let Err(error) = PostMessageW(
                    Some(HWND(window_handle as *mut _)),
                    WM_SHOULDQUIT,
                    WPARAM(0),
                    LPARAM(0),
                ) {
                    panic!("Error posting message: {:?}", error);
                }
            }
            TRUE
        }
        _ => FALSE,
    }
}
