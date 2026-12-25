//! The settings window on Windows: glass without a title bar, and its shadow.

use crate::i18n::tr;
use crate::ui::{Layer, Ui};
use windows::core::{w, HSTRING, Interface, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::ContainerVisual;

/// What Windows calls with messages for the window.
pub type Proc = WNDPROC;

/// The shadow is a window of its own, below the other, so that clicks beside
/// the settings reach what is there.
const SHADOW: f32 = 36.0;
const DOWN: f32 = 8.0;

pub struct Frame {
    window: HWND,
    _targets: [DesktopWindowTarget; 2],
    /// What draws the shadow.
    _shadow: Layer,
}

impl Frame {
    pub fn open(ui: &Ui, proc: Proc, size: (f32, f32), round: f32, root: &ContainerVisual) -> Result<Self> {
        let large = (size.0 + SHADOW * 2.0, size.1 + SHADOW * 2.0);
        let dark = ui.layer(large, |c| {
            c.card((SHADOW, SHADOW + DOWN, size.0, size.1), round, &c.color((0.0, 0.0, 0.0), 1.0)?);
            Ok(())
        })?;
        dark.look(ui, 0.42, 11.0, 1.0, 1)?;
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let class = |name, proc| {
                RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: proc,
                    hInstance: instance,
                    lpszClassName: name,
                    hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                    hIcon: LoadIconW(Some(instance), windows::core::PCWSTR(1 as _)).unwrap_or_default(),
                    ..Default::default()
                })
            };
            class(w!("SkylightSettings"), proc);
            class(w!("SkylightSettingsShadow"), Some(nothing));
            let px = |v: f32| (v * ui.scale).round() as i32;
            let (w, h) = (px(size.0), px(size.1));
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            // Lower than the middle, so the island stays in view.
            let (x, y) = ((sw - w) / 2, ((sh - h) * 2 / 3).max(0));
            let title = HSTRING::from(tr("Skylight settings"));
            let shadow = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("SkylightSettingsShadow"), &title, WS_POPUP,
                x - px(SHADOW), y - px(SHADOW), px(large.0), px(large.1), None, None, Some(instance), None,
            )?;
            // A window stays above the one it belongs to.
            let window = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW, w!("SkylightSettings"), &title,
                WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX, x, y, w, h, Some(shadow), None, Some(instance), None,
            )?;
            // Clicks beside the round corners belong to what is there. The glass
            // has smoother edges than this, so it leaves them some room.
            let turn = px(round * 2.0) - 4;
            SetWindowRgn(window, Some(CreateRoundRectRgn(-1, -1, w + 2, h + 2, turn, turn)), false);
            let on = |window, root: &ContainerVisual| -> Result<DesktopWindowTarget> {
                let target = ui.c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(window, false)?;
                target.SetRoot(root)?;
                Ok(target)
            };
            let below = ui.c.CreateContainerVisual()?;
            below.SetSize(ui.v2(large))?;
            below.Children()?.InsertAtTop(&dark.visual)?;
            let targets = [on(window, root)?, on(shadow, &below)?];
            let _ = ShowWindow(shadow, SW_SHOWNOACTIVATE);
            let _ = ShowWindow(window, SW_SHOW);
            let _ = SetForegroundWindow(window);
            Ok(Self { window, _targets: targets, _shadow: dark })
        }
    }

    /// Where it is on the screen, unless it is minimized.
    pub fn area(&self) -> Option<RECT> {
        let mut at = RECT::default();
        unsafe { (!IsIconic(self.window).as_bool() && GetWindowRect(self.window, &mut at).is_ok()).then_some(at) }
    }

    pub fn front(&self) {
        unsafe {
            let _ = ShowWindow(self.window, SW_RESTORE);
            let _ = SetForegroundWindow(self.window);
        }
    }

    /// Changes the title bar after a language switch.
    pub fn set_title(&self, title: &str) {
        unsafe {
            let _ = SetWindowTextW(self.window, &HSTRING::from(title));
        }
    }

    /// Whether Ctrl, Alt, Shift and Win are held.
    pub fn held(&self) -> [bool; 4] {
        [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN].map(|k| unsafe { GetKeyState(k.0 as i32) } < 0)
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        unsafe {
            let shadow = GetWindow(self.window, GW_OWNER);
            let _ = DestroyWindow(self.window);
            if let Ok(shadow) = shadow {
                let _ = DestroyWindow(shadow);
            }
        }
    }
}

/// Takes the shadow along after the window was moved, minimized or shown again.
pub unsafe fn follow(window: HWND) {
    unsafe {
        let Ok(shadow) = GetWindow(window, GW_OWNER) else { return };
        let (mut at, mut own) = (RECT::default(), RECT::default());
        if IsIconic(window).as_bool() {
            let _ = ShowWindow(shadow, SW_HIDE);
        } else if GetWindowRect(window, &mut at).is_ok() && GetWindowRect(shadow, &mut own).is_ok() {
            let side = |a: i32, b: i32, own: (i32, i32)| a - ((own.1 - own.0) - (b - a)) / 2;
            let (x, y) = (side(at.left, at.right, (own.left, own.right)), side(at.top, at.bottom, (own.top, own.bottom)));
            let _ = SetWindowPos(shadow, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}

unsafe extern "system" fn nothing(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}
