use windows::Win32::{
    Foundation::{CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, HANDLE},
    System::Threading::GetCurrentProcess,
};

#[repr(transparent)]
pub struct Handle(HANDLE);

unsafe impl Send for Handle {}

impl Handle {
    pub fn attach(handle: HANDLE) -> Self {
        Self(handle)
    }

    pub fn as_raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

impl Clone for Handle {
    fn clone(&self) -> Self {
        let mut new_handle = HANDLE(std::ptr::null_mut());
        unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                self.0,
                GetCurrentProcess(),
                &mut new_handle,
                0,
                false,
                DUPLICATE_SAME_ACCESS,
            )
            .expect("Failed to duplicate handle!");
        }
        Handle(new_handle)
    }
}

pub fn duplicate_handle(handle: HANDLE) -> HANDLE {
    let mut new_handle = HANDLE(std::ptr::null_mut());
    unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            handle,
            GetCurrentProcess(),
            &mut new_handle,
            0,
            false,
            DUPLICATE_SAME_ACCESS,
        )
        .expect("Failed to duplicate handle!");
    }
    new_handle
}
