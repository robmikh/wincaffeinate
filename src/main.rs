use std::sync::atomic::{AtomicIsize, Ordering};

use clap::Parser;
use windows::{
    Win32::{
        Foundation::{FALSE, HWND, LPARAM, TRUE, WPARAM},
        System::{
            Console::{CTRL_C_EVENT, SetConsoleCtrlHandler},
            Power::{
                ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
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

use crate::{cli::CliArgs, process::ProcessWait, utility::UtilityWait};

mod cli;
mod handle;
mod process;
mod utility;
mod wait;

static MESSAGE_WINDOW_HANDLE: AtomicIsize = AtomicIsize::new(0);
const WM_SHOULDQUIT: u32 = WM_USER + 1;
const TIMER_ID: usize = 27;

fn main() -> Result<()> {
    let mut args = CliArgs::parse();

    if args.utility.is_some() && args.wait.is_some() {
        // Ignore the process wait
        args.wait = None;
    }

    let exit_code = run(&args)?;
    if let Some(exit_code) = exit_code {
        std::process::exit(exit_code as i32);
    }

    Ok(())
}

fn run(args: &CliArgs) -> Result<Option<u32>> {
    let flags = {
        let mut flags = ES_CONTINUOUS;

        if args.display {
            flags |= ES_DISPLAY_REQUIRED;
        }

        if args.idle {
            flags |= ES_SYSTEM_REQUIRED;
        }

        // Looks like the default is `-i` if nothing is selected.
        if !args.display && !args.idle {
            flags |= ES_SYSTEM_REQUIRED;
        }

        flags
    };

    // The timer behaves slightly differently if we're launching a utility
    let has_utility = args.utility.is_some();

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
                    WM_SHOULDQUIT => unsafe {
                        PostQuitMessage(0);
                    },
                    WM_TIMER => {
                        if has_utility {
                            unsafe {
                                SetThreadExecutionState(ES_CONTINUOUS);
                            }
                        } else {
                            unsafe {
                                PostQuitMessage(0);
                            }
                        }
                    }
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
        let process_wait = ProcessWait::new(pid, window_handle, WM_SHOULDQUIT)?;
        Some(process_wait)
    } else {
        None
    };

    // Setup the utility wait
    let utility_wait = if let Some(utility_name) = &args.utility {
        let utility_args: Vec<_> = args.command_arguments.iter().map(|x| x.as_str()).collect();
        let utility_wait =
            UtilityWait::new(&utility_name, &utility_args, window_handle, WM_SHOULDQUIT)?;
        Some(utility_wait)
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
    if let Some(process_wait) = process_wait {
        process_wait.join()?;
    }

    let mut exit_code = None;
    if let Some(utility_wait) = utility_wait {
        exit_code = utility_wait.join()?;
    }

    Ok(exit_code)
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
