//! Um mutex por SID no namespace Local da sessão, antes de iniciar o eframe.
use std::{
    io,
    marker::PhantomData,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Security::{
            GetLengthSid, GetTokenInformation, SECURITY_MAX_SID_SIZE, TOKEN_QUERY, TOKEN_USER,
            TokenUser,
        },
        System::Threading::*,
        UI::WindowsAndMessaging::*,
    },
    core::{PCWSTR, w},
};

pub const PROPERTY: PCWSTR = w!("ControleLampada.Activate");

pub struct Primary {
    mutex: OwnedHandle,
    // ReleaseMutex precisa rodar na mesma thread que adquiriu o mutex.
    owner: PhantomData<*mut ()>,
    pub message: u32,
}

impl Drop for Primary {
    fn drop(&mut self) {
        // SAFETY: o guard fica na thread principal até run_native retornar.
        let released = unsafe { ReleaseMutex(self.mutex.as_raw_handle()) };
        debug_assert_ne!(released, 0, "ReleaseMutex: {}", io::Error::last_os_error());
    }
}

fn instance_name() -> io::Result<Vec<u16>> {
    #[repr(C)]
    #[derive(Default)]
    struct User {
        info: TOKEN_USER,
        // O SID vem no mesmo buffer, logo após TOKEN_USER.
        sid: [u32; SECURITY_MAX_SID_SIZE as usize / 4],
    }
    let mut user = User::default();
    let mut token = null_mut();
    // SAFETY: o token aberto é nosso. O buffer é alinhado e permanece vivo
    // enquanto lemos os bytes do SID validado pelo Windows.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = OwnedHandle::from_raw_handle(token);
        let mut len = 0;
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            (&raw mut user).cast(),
            size_of::<User>() as u32,
            &mut len,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let sid = user.info.User.Sid;
        let bytes = std::slice::from_raw_parts(sid.cast::<u8>(), GetLengthSid(sid) as usize);
        let mut name = String::from(r"Local\ControleLampada.");
        for byte in bytes {
            use std::fmt::Write;
            write!(name, "{byte:02x}").unwrap();
        }
        Ok(name.encode_utf16().chain([0]).collect())
    }
}

pub fn acquire() -> io::Result<Option<Primary>> {
    acquire_named(&instance_name()?)
}

fn acquire_named(name: &[u16]) -> io::Result<Option<Primary>> {
    assert_eq!(name.last(), Some(&0));
    // SAFETY: nome terminado em zero e handle próprio, válido durante a espera.
    unsafe {
        let message = RegisterWindowMessageW(name.as_ptr());
        if message == 0 {
            return Err(io::Error::last_os_error());
        }
        // SYNCHRONIZE permite aguardar. A liberação depende da posse do
        // mutex pela thread. MUTEX_MODIFY_STATE é reservado pelo Windows.
        let handle = CreateMutexExW(
            null(),
            name.as_ptr(),
            CREATE_MUTEX_INITIAL_OWNER,
            SYNCHRONIZATION_SYNCHRONIZE,
        );
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let existing = GetLastError() == ERROR_ALREADY_EXISTS;
        let mutex = OwnedHandle::from_raw_handle(handle);
        if existing {
            // A primeira execução pode estar criando o contexto gráfico. Se
            // ela sair antes de registrar a janela, somente um dos concorrentes
            // adquire o mutex. Um timeout nunca autoriza uma segunda GUI.
            let start = Instant::now();
            loop {
                if EnumWindows(Some(activate), message as LPARAM) == 0
                    && GetLastError() == ERROR_SUCCESS
                {
                    return Ok(None);
                }
                match WaitForSingleObject(handle, 50) {
                    WAIT_OBJECT_0 | WAIT_ABANDONED => break,
                    WAIT_TIMEOUT if start.elapsed() < Duration::from_secs(15) => continue,
                    WAIT_TIMEOUT => return Ok(None),
                    _ => return Err(io::Error::last_os_error()),
                }
            }
        }
        Ok(Some(Primary {
            mutex,
            owner: PhantomData,
            message,
        }))
    }
}

unsafe extern "system" fn activate(hwnd: HWND, message: LPARAM) -> i32 {
    // SAFETY: EnumWindows inclui janelas ocultas. Só a janela que publicou
    // a mensagem desta conta recebe o pedido, independentemente do título.
    unsafe {
        if GetPropW(hwnd, PROPERTY) as isize == message {
            let mut pid = 0;
            if GetWindowThreadProcessId(hwnd, &mut pid) != 0 {
                AllowSetForegroundWindow(pid);
                if PostMessageW(hwnd, message as u32, 0, 0) != 0 {
                    SetLastError(ERROR_SUCCESS);
                    return 0;
                }
            }
        }
        1
    }
}

#[test]
fn primary_releases_mutex_while_another_handle_is_open() {
    let name: Vec<_> = format!(r"Local\ControleLampada.Test.{}", std::process::id())
        .encode_utf16()
        .chain([0])
        .collect();
    let primary = acquire_named(&name).unwrap().unwrap();
    let other = primary.mutex.try_clone().unwrap();
    // A thread dona continua viva. Uma espera em outra thread distingue
    // uma liberação normal de uma aquisição recursiva ou de abandono.
    let probe = || {
        std::thread::scope(|scope| {
            scope
                .spawn(|| unsafe {
                    let result = WaitForSingleObject(other.as_raw_handle(), 0);
                    if result == WAIT_OBJECT_0 || result == WAIT_ABANDONED {
                        assert_ne!(ReleaseMutex(other.as_raw_handle()), 0);
                    }
                    result
                })
                .join()
                .unwrap()
        })
    };
    assert_eq!(probe(), WAIT_TIMEOUT);
    drop(primary);
    assert_eq!(probe(), WAIT_OBJECT_0);
}
