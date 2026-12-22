//! Teste interativo com o Explorer, sem perfil e sem conexão à lâmpada.
#![cfg(windows)]

use std::{
    mem::size_of,
    process::{Child, Command},
    ptr::{null, null_mut},
    thread::sleep,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, RECT},
        UI::{
            Input::KeyboardAndMouse::IsWindowEnabled,
            Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

struct TestApp(Child);

impl TestApp {
    fn start(args: &[&str]) -> Self {
        Self(
            Command::new(env!("CARGO_BIN_EXE_controle-lampada"))
                .args(args)
                .env_remove("LOCALAPPDATA")
                .spawn()
                .unwrap(),
        )
    }

    fn window(&self) -> HWND {
        // Outra versão pode estar aberta com o mesmo título. Nunca escolher
        // uma janela sem conferir que pertence a este processo de teste.
        unsafe {
            let mut hwnd = null_mut();
            loop {
                hwnd = FindWindowExW(null_mut(), hwnd, null(), w!("Lâmpada do quarto"));
                let mut pid = 0;
                if hwnd.is_null()
                    || (GetWindowThreadProcessId(hwnd, &mut pid) != 0 && pid == self.0.id())
                {
                    return hwnd;
                }
            }
        }
    }

    fn expect_exit(&mut self, label: &str) {
        wait(label, || self.0.try_wait().unwrap().is_some());
        assert!(self.0.wait().unwrap().success());
    }

    fn secondary(args: &[&str]) {
        let mut app = Self::start(args);
        wait("segunda execução sai sem janela", || {
            assert!(app.window().is_null());
            app.0.try_wait().unwrap().is_some()
        });
        assert!(app.0.wait().unwrap().success());
    }
}

impl Drop for TestApp {
    fn drop(&mut self) {
        // Em caso de falha, encerra exclusivamente o filho criado pelo teste.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn wait(label: &str, mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(8), "{label}");
        sleep(Duration::from_millis(50));
    }
    println!("OK — {label}");
}

fn confirming(hwnd: HWND) -> bool {
    // SAFETY: marca da confirmação na própria janela do filho de teste.
    unsafe { GetPropW(hwnd, w!("ControleLampada.Confirming")) == hwnd }
}

fn prompt(hwnd: HWND) {
    unsafe {
        assert_ne!(PostMessageW(hwnd, WM_CLOSE, 0, 0), 0);
        wait("X solicita a confirmação na própria janela", || {
            confirming(hwnd) && IsWindowVisible(hwnd) != 0
        });
        assert_ne!(IsWindowEnabled(hwnd), 0);
        assert_eq!(GetLastActivePopup(hwnd), hwnd);
    }
}

// Reproduz a mensagem assíncrona enviada pelo modal em tray::Confirmation.
// Os cliques nos widgets egui são testados sem janela em gui::close.
fn choose(hwnd: HWND, action: usize) {
    assert!(confirming(hwnd));
    unsafe {
        assert_ne!(PostMessageW(hwnd, WM_APP + 2, action, 0), 0);
    }
    wait("diálogo fechado", || !confirming(hwnd));
}

#[test]
#[ignore = "requer uma sessão interativa do Windows com o Explorer"]
fn tray_lifecycle() {
    let mut apps = [
        TestApp::start(&[]),
        TestApp::start(&["--gui"]),
        TestApp::start(&[]),
    ];
    wait("aberturas simultâneas deixam um único processo", || {
        let mut running = 0;
        for app in &mut apps {
            match app.0.try_wait().unwrap() {
                Some(status) => assert!(status.success()),
                None => running += 1,
            }
        }
        running == 1
    });
    let app = apps
        .iter_mut()
        .find_map(|app| app.0.try_wait().unwrap().is_none().then_some(app))
        .unwrap();
    // SAFETY: só enviamos mensagens ao HWND do filho identificado pelo PID.
    // Os buffers de saída são locais e válidos pelas chamadas síncronas.
    unsafe {
        let mut hwnd = null_mut();
        wait("janela do processo de teste", || {
            hwnd = app.window();
            !hwnd.is_null() && IsWindowVisible(hwnd) != 0
        });
        let thread = GetWindowThreadProcessId(hwnd, null_mut());
        let icon = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: hwnd,
            uID: 1,
            ..Default::default()
        };
        let registered = || Shell_NotifyIconGetRect(&icon, &mut RECT::default()) >= 0;
        let visible = || IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0;
        let hidden = || IsWindowVisible(hwnd) == 0 && registered();
        let post = |msg, wp, lp| {
            assert_eq!(GetWindowThreadProcessId(hwnd, null_mut()), thread);
            assert_ne!(PostMessageW(hwnd, msg, wp, lp), 0);
        };
        // Simula o formato de callback NOTIFYICON_VERSION_4, sem mover o mouse.
        let notify = |event| post(WM_APP + 1, (200 << 16) | 200, ((1 << 16) | event) as isize);
        let menu = |key: u8| {
            notify(WM_CONTEXTMENU);
            wait("menu da bandeja", || {
                let mut info = GUITHREADINFO {
                    cbSize: size_of::<GUITHREADINFO>() as u32,
                    ..Default::default()
                };
                GetGUIThreadInfo(thread, &mut info) != 0 && info.hwndMenuOwner == hwnd
            });
            post(WM_CHAR, key as usize, 1);
        };
        wait("ícone registrado no Shell", registered);
        TestApp::secondary(&[]);
        post(WM_SYSCOMMAND, SC_MINIMIZE as usize, 0);
        wait("minimizar oculta", hidden);
        TestApp::start(&["--help"]).expect_exit("CLI independente");
        assert!(hidden());
        TestApp::secondary(&["--gui"]);
        wait("--gui restaura depois de minimizar", visible);
        assert!(!confirming(hwnd));
        prompt(hwnd);
        post(WM_CLOSE, 0, 0);
        TestApp::secondary(&[]);
        assert!(confirming(hwnd));
        choose(hwnd, 0);
        wait("Cancelar mantém a janela ativa", || {
            visible() && IsWindowEnabled(hwnd) != 0
        });
        prompt(hwnd);
        // Esc apenas na fila da janela identificada, sem injetar input global.
        post(WM_KEYDOWN, 0x1b, 0x00010001);
        post(WM_KEYUP, 0x1b, 0xc0010001u32 as isize);
        wait("Esc cancela no egui", || !confirming(hwnd) && visible());
        prompt(hwnd);
        post(WM_SYSCOMMAND, SC_MINIMIZE as usize, 0);
        wait("minimizar também descarta o modal", || {
            hidden() && !confirming(hwnd)
        });
        notify(WM_LBUTTONUP);
        wait("restaura sem confirmação pendente", || {
            visible() && !confirming(hwnd)
        });
        prompt(hwnd);
        choose(hwnd, 1);
        wait("Manter na bandeja oculta", hidden);
        let recreated = RegisterWindowMessageW(w!("TaskbarCreated"));
        assert_ne!(recreated, 0);
        post(recreated, 0, 0);
        TestApp::secondary(&[]);
        wait("sem argumentos restaura a mesma janela", visible);
        assert!(registered());
        post(WM_SYSCOMMAND, SC_MINIMIZE as usize, 0);
        wait("minimizar oculta de novo", hidden);
        notify(WM_LBUTTONUP);
        wait("clique restaura", visible);
        prompt(hwnd);
        choose(hwnd, 1);
        wait("oculta antes de Abrir", hidden);
        menu(b'a');
        wait("Abrir restaura", visible);
        prompt(hwnd);
        choose(hwnd, 1);
        wait("oculta de novo", hidden);
        menu(b's');
        wait("ícone removido", || !registered());
        app.expect_exit("Sair encerra o processo sem perguntar");

        let mut next = TestApp::start(&["--gui"]);
        wait("nova execução adquire o mutex", || {
            IsWindowVisible(next.window()) != 0
        });
        prompt(next.window());
        choose(next.window(), 2);
        next.expect_exit("Encerrar sai sem perguntar de novo");
    }
}
