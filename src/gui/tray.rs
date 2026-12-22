//! A janela do eframe já tem um loop Win32. O Shell envia os eventos a ela
//! mesmo oculta, sem depender de um novo frame do egui para restaurá-la.
use super::{close::Choice, instance::PROPERTY};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    io,
    mem::size_of,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::IsWindowEnabled, Shell::*, WindowsAndMessaging::*},
    },
    core::{PCWSTR, w},
};

const ICON_ID: u32 = 1;
const TRAY_EVENT: u32 = WM_APP + 1;
const CONFIRM_RESULT: u32 = WM_APP + 2;
const CONFIRMING: PCWSTR = w!("ControleLampada.Confirming");
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const OPEN: i32 = 1;
const EXIT: i32 = 2;

pub fn install(cc: &eframe::CreationContext<'_>, activation: u32) -> io::Result<()> {
    let handle = cc.window_handle().map_err(io::Error::other)?;
    let RawWindowHandle::Win32(window) = handle.as_raw() else {
        return Err(io::Error::other("Janela Win32 indisponível"));
    };
    let hwnd = window.hwnd.get() as HWND;
    // SAFETY: o criador do App roda na thread dona da janela. O callback
    // recebe os números das mensagens, sem empréstimos do App ou de cc.
    unsafe {
        let created = RegisterWindowMessageW(w!("TaskbarCreated"));
        if SetWindowSubclass(
            hwnd,
            Some(window_proc),
            activation as usize,
            created as usize,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        // Permite somente o pedido de ativação de uma execução não elevada.
        ChangeWindowMessageFilterEx(hwnd, activation, MSGFLT_ALLOW, null_mut());
        add_icon(hwnd);
        // Publicar por último: a partir daqui já podemos receber ativações.
        if SetPropW(hwnd, PROPERTY, activation as _) == 0 {
            let error = io::Error::last_os_error();
            detach(hwnd, activation as usize);
            return Err(error);
        }
        Ok(())
    }
}

fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        ..Default::default()
    }
}

fn add_icon(hwnd: HWND) -> bool {
    let mut data = icon_data(hwnd);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    data.uCallbackMessage = TRAY_EVENT;
    for (dest, ch) in data
        .szTip
        .iter_mut()
        .zip("Lâmpada do quarto".encode_utf16())
    {
        *dest = ch;
    }
    // SAFETY: recurso ICON 1 de assets/app.rc. LR_SHARED deixa o ícone
    // sob gestão do Windows. O Shell copia os dados durante a chamada.
    unsafe {
        data.hIcon = LoadImageW(
            GetModuleHandleW(null()),
            std::ptr::without_provenance(1), // MAKEINTRESOURCEW(1)
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_SHARED,
        );
        if data.hIcon.is_null()
            || (Shell_NotifyIconW(NIM_ADD, &data) == 0 && Shell_NotifyIconW(NIM_MODIFY, &data) == 0)
        {
            return false;
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        if Shell_NotifyIconW(NIM_SETVERSION, &data) == 0 {
            Shell_NotifyIconW(NIM_DELETE, &data);
            return false;
        }
        true
    }
}

fn detach(hwnd: HWND, activation: usize) {
    // SAFETY: usa os mesmos identificadores do registro, na thread da janela.
    unsafe {
        RemovePropW(hwnd, PROPERTY);
        RemovePropW(hwnd, CONFIRMING);
        RemoveWindowSubclass(hwnd, Some(window_proc), activation);
        Shell_NotifyIconW(NIM_DELETE, &icon_data(hwnd));
    }
}

fn restore(hwnd: HWND) {
    // SAFETY: janela recebida do Windows. SW_SHOW preserva o estado maximizado.
    unsafe {
        let mode = if IsIconic(hwnd) != 0 {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        ShowWindow(hwnd, mode);
        SetForegroundWindow(GetLastActivePopup(hwnd));
        PostMessageW(hwnd, WM_PAINT, 0, 0);
    }
}

fn hide(hwnd: HWND) {
    // SAFETY: só ocultar com ícone acessível, inclusive se o Explorer caiu.
    unsafe {
        RemovePropW(hwnd, CONFIRMING);
        if Shell_NotifyIconW(NIM_MODIFY, &icon_data(hwnd)) != 0 || add_icon(hwnd) {
            ShowWindow(hwnd, SW_HIDE);
        } else {
            restore(hwnd);
        }
    }
}

pub struct Confirmation(HWND);

pub fn confirmation(frame: &eframe::Frame) -> Option<Confirmation> {
    let RawWindowHandle::Win32(window) = frame.window_handle().ok()?.as_raw() else {
        return None;
    };
    let hwnd = window.hwnd.get() as HWND;
    // SAFETY: a propriedade é apenas uma marca na janela do frame atual.
    unsafe { (!GetPropW(hwnd, CONFIRMING).is_null()).then_some(Confirmation(hwnd)) }
}

impl Confirmation {
    pub fn answer(self, choice: Choice) {
        // ShowWindow pode reentrar no winit. Só executar a ação depois que
        // o eframe terminar o desenho e liberar os locks da janela.
        let action = match choice {
            Choice::Cancel => 0,
            Choice::Tray => 1,
            Choice::Exit => 2,
        };
        // SAFETY: HWND do frame atual, sem ponteiros na mensagem.
        unsafe {
            PostMessageW(self.0, CONFIRM_RESULT, action, 0);
        }
    }
}

fn request_confirmation(hwnd: HWND) {
    // SAFETY: chamada na thread da janela. X repetido mantém o mesmo modal.
    unsafe {
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            restore(hwnd);
        }
        SetPropW(hwnd, CONFIRMING, hwnd);
        PostMessageW(hwnd, WM_PAINT, 0, 0);
    }
}

fn exit(hwnd: HWND, activation: usize) {
    // Remova o interceptador antes de devolver WM_CLOSE ao winit. Oculto,
    // o eframe precisa de uma repintura para consumir CloseRequested.
    detach(hwnd, activation);
    // SAFETY: ainda estamos no callback da janela principal.
    unsafe {
        if PostMessageW(hwnd, WM_CLOSE, 0, 0) == 0 || PostMessageW(hwnd, WM_PAINT, 0, 0) == 0 {
            restore(hwnd);
        }
    }
}

fn menu(hwnd: HWND, position: WPARAM) -> i32 {
    // A versão 4 entrega coordenadas de tela com sinal (inclusive em
    // monitores à esquerda) e também suporta o menu aberto pelo teclado.
    let x = position as i16 as i32;
    let y = (position >> 16) as i16 as i32;
    // SAFETY: menu local, strings estáticas e handle válido até DestroyMenu.
    unsafe {
        let popup = CreatePopupMenu();
        if popup.is_null() {
            return OPEN;
        }
        let command = if AppendMenuW(popup, MF_STRING, OPEN as usize, w!("&Abrir")) != 0
            && AppendMenuW(popup, MF_STRING, EXIT as usize, w!("&Sair")) != 0
        {
            SetForegroundWindow(hwnd);
            let selected = TrackPopupMenu(
                popup,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                x,
                y,
                0,
                hwnd,
                null(),
            );
            PostMessageW(hwnd, WM_NULL, 0, 0);
            selected
        } else {
            OPEN
        };
        DestroyMenu(popup);
        command
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    activation: usize,
    taskbar_created: usize,
) -> LRESULT {
    // SAFETY: parâmetros fornecidos por SetWindowSubclass. Encaminha ao
    // winit as mensagens que não consumimos, inclusive WM_NCDESTROY.
    unsafe {
        match msg {
            _ if msg as usize == activation => {
                restore(hwnd);
                return 0;
            }
            WM_CLOSE if IsWindowEnabled(hwnd) == 0 => {
                restore(hwnd);
                return 0;
            }
            WM_CLOSE => {
                request_confirmation(hwnd);
                return 0;
            }
            CONFIRM_RESULT => {
                if !RemovePropW(hwnd, CONFIRMING).is_null() {
                    match wp {
                        1 => hide(hwnd),
                        2 => exit(hwnd, activation),
                        _ => {}
                    }
                }
                return 0;
            }
            WM_SIZE if wp == SIZE_MINIMIZED as usize => {
                let result = DefSubclassProc(hwnd, msg, wp, lp);
                hide(hwnd);
                return result;
            }
            TRAY_EVENT if (lp as u32 >> 16) == ICON_ID => {
                let action = match lp as u16 as u32 {
                    WM_LBUTTONUP | NIN_SELECT | NIN_KEYSELECT => OPEN,
                    WM_CONTEXTMENU if IsWindowEnabled(hwnd) == 0 => OPEN,
                    WM_CONTEXTMENU => menu(hwnd, wp),
                    _ => return 0,
                };
                match action {
                    OPEN => restore(hwnd),
                    EXIT => exit(hwnd, activation),
                    _ => {}
                }
                return 0;
            }
            WM_NCDESTROY => detach(hwnd, activation),
            _ if taskbar_created != 0 && msg as usize == taskbar_created => {
                // O Explorer recriou a barra. Nunca deixe uma janela oculta
                // sem ícone caso o novo registro falhe.
                if !add_icon(hwnd) {
                    restore(hwnd);
                }
                return 0;
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, wp, lp)
    }
}
