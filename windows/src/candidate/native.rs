//! A thread-owned layered popup. The system STATIC class needs no callback
//! into this DLL. The window manager keeps the most recent complete frame.
use super::{px, Bounds, Layout, Panel};
use hoho_core::Answer;
use windows::core::{w, Error, Owned, Result};
use windows::Win32::Foundation::{COLORREF, E_FAIL, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*};

#[derive(Default)]
pub(crate) struct CandidateWindow {
    hwnd: Option<HWND>,
}

impl CandidateWindow {
    pub(crate) fn update(&mut self, answer: &Answer, caret: RECT) -> Result<()> {
        let Some(panel) = Panel::from_answer(answer) else {
            self.hide();
            return Ok(());
        };
        let result = self.display(&panel, caret);
        if result.is_err() {
            self.hide();
        }
        result
    }

    pub(crate) fn hide(&mut self) {
        if let Some(hwnd) = self.hwnd.take() {
            // SAFETY: only this service owns the popup, on its creating thread.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }

    fn display(&mut self, panel: &Panel, mut caret: RECT) -> Result<()> {
        // SAFETY: the OS copies the RECT and fills the local monitor structures.
        // No pointer into the candidate or the text service is put in the HWND.
        unsafe {
            if caret == RECT::default() {
                let mut pos = POINT::default();
                GetCursorPos(&mut pos)?;
                caret = RECT {
                    left: pos.x,
                    top: pos.y,
                    right: pos.x.saturating_add(1),
                    bottom: pos.y.saturating_add(1),
                };
            }
            let monitor = MonitorFromRect(&caret, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(monitor, &mut info).ok()?;
            let work = info.rcWork;
            if work.right <= work.left || work.bottom <= work.top {
                return Err(Error::from_hresult(E_FAIL));
            }
            // Create on the target monitor so GetDpiForWindow observes the
            // client's current DPI context, without changing the host's policy.
            if self
                .hwnd
                .is_some_and(|h| MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) != monitor)
            {
                self.hide();
            }
            let hwnd = match self.hwnd {
                Some(hwnd) => hwnd,
                None => {
                    let hwnd = CreateWindowExW(
                        WS_EX_TOOLWINDOW
                            | WS_EX_NOACTIVATE
                            | WS_EX_TOPMOST
                            | WS_EX_LAYERED
                            | WS_EX_TRANSPARENT,
                        w!("STATIC"),
                        w!(""),
                        WS_POPUP,
                        caret.left.clamp(work.left, work.right - 1),
                        caret.top.clamp(work.top, work.bottom - 1),
                        1,
                        1,
                        None,
                        None,
                        None,
                        None,
                    )?;
                    self.hwnd = Some(hwnd);
                    hwnd
                }
            };
            let dpi = GetDpiForWindow(hwnd);
            let mut canvas = Canvas::new(dpi)?;
            let layout = Layout::place(
                caret.into(),
                work.into(),
                dpi,
                panel.rows.len(),
                canvas.preferred_width(panel),
            );
            canvas.paint(panel, &layout)?;
            let point = POINT {
                x: layout.x,
                y: layout.y,
            };
            let size = SIZE {
                cx: layout.width,
                cy: layout.height,
            };
            let origin = POINT::default();
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&point),
                Some(&size),
                Some(canvas.dc),
                Some(&origin),
                COLORREF(0),
                None,
                ULW_OPAQUE,
            )?;
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
            )
        }
    }
}

impl Drop for CandidateWindow {
    fn drop(&mut self) {
        self.hide();
    }
}

impl From<RECT> for Bounds {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

/// Delete the private DC before its selected bitmap or fonts, even on error.
struct Canvas {
    dc: HDC,
    bitmap: Option<Owned<HBITMAP>>,
    text: Owned<HFONT>,
    small: Owned<HFONT>,
    dpi: u32,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: the memory DC was created here and is never shared.
        unsafe {
            let _ = DeleteDC(self.dc);
        }
    }
}

impl Canvas {
    fn new(dpi: u32) -> Result<Self> {
        // SAFETY: the font name is a static UTF-16 string. Owned deletes
        // every allocated font. We check allocations before selecting them.
        let font = |height| unsafe {
            let face = CreateFontW(
                -px(dpi, height),
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                w!("Microsoft JhengHei UI"),
            );
            if face.is_invalid() {
                Err(Error::from_hresult(E_FAIL))
            } else {
                Ok(Owned::new(face))
            }
        };
        let text = font(18)?;
        let small = font(14)?;
        // SAFETY: a memory DC on the current thread, not the client's DC.
        let dc = unsafe { CreateCompatibleDC(None) };
        if dc.is_invalid() {
            return Err(Error::from_hresult(E_FAIL));
        }
        Ok(Self {
            dc,
            bitmap: None,
            text,
            small,
            dpi,
        })
    }

    fn measure(&self, text: &str, font: HFONT) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let mut size = SIZE::default();
        let units: Vec<_> = text.encode_utf16().collect();
        // SAFETY: GDI reads the supplied slice synchronously and does not retain it.
        unsafe {
            SelectObject(self.dc, font.into());
            let _ = GetTextExtentPoint32W(self.dc, &units, &mut size);
        }
        size.cx
    }

    fn preferred_width(&self, panel: &Panel) -> i32 {
        let title = self.measure(panel.text, *self.text)
            + self.measure(panel.input, *self.small)
            + self.measure(&panel.page, *self.small)
            + px(self.dpi, 56);
        panel
            .rows
            .iter()
            .map(|r| {
                self.measure(r.text, *self.text)
                    + self.measure(&r.hint, *self.small)
                    + px(self.dpi, 72)
            })
            .fold(title, i32::max)
    }

    fn fill(&self, rect: RECT, color: COLORREF) {
        // SAFETY: the DC brush is a borrowed stock object, never deleted by us.
        unsafe {
            SetDCBrushColor(self.dc, color);
            FillRect(self.dc, &rect, HBRUSH(GetStockObject(DC_BRUSH).0));
        }
    }

    fn label(
        &self,
        mut rect: RECT,
        text: &str,
        font: HFONT,
        color: COLORREF,
        align: DRAW_TEXT_FORMAT,
    ) {
        if text.is_empty() || rect.right <= rect.left {
            return;
        }
        let mut units: Vec<_> = text.encode_utf16().collect();
        // SAFETY: DrawTextW receives an explicit length, never DT_MODIFYSTRING.
        // DT_NOPREFIX preserves ampersands in names like A. Lange & Söhne.
        unsafe {
            SelectObject(self.dc, font.into());
            SetTextColor(self.dc, color);
            DrawTextW(
                self.dc,
                &mut units,
                &mut rect,
                DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | DT_VCENTER | align,
            );
        }
    }

    fn paint(&mut self, panel: &Panel, layout: &Layout) -> Result<()> {
        let Layout {
            width,
            height,
            header,
            row,
            pad,
            ..
        } = *layout;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: a bounded top-down 32-bit bitmap owned by the canvas.
        unsafe {
            let mut pixels = std::ptr::null_mut();
            let bitmap = Owned::new(CreateDIBSection(
                Some(self.dc),
                &info,
                DIB_RGB_COLORS,
                &mut pixels,
                None,
                0,
            )?);
            if SelectObject(self.dc, (*bitmap).into()).is_invalid() {
                return Err(Error::from_hresult(E_FAIL));
            }
            self.bitmap = Some(bitmap);
            SetBkMode(self.dc, TRANSPARENT);
        }
        let unit = |value| px(self.dpi, value);
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        // Respect the user's Windows high-contrast colour pair.
        let sys = |key| unsafe { COLORREF(GetSysColor(key)) };
        let paper = sys(COLOR_WINDOW);
        let ink = sys(COLOR_WINDOWTEXT);
        let highlight = sys(COLOR_HIGHLIGHT);
        let selected = sys(COLOR_HIGHLIGHTTEXT);
        let rule = sys(COLOR_3DSHADOW);
        self.fill(rect(0, 0, width, height), rule);
        self.fill(rect(1, 1, width - 1, height - 1), paper);
        let edge = unit(14);
        let right = width - edge;
        let page = self.measure(&panel.page, *self.small).min(width / 4);
        let code = self.measure(panel.input, *self.small).min(width / 3);
        let start = edge + code + if code > 0 { unit(12) } else { 0 };
        self.label(
            rect(edge, 1, edge + code, header),
            panel.input,
            *self.small,
            ink,
            DT_LEFT,
        );
        self.label(
            rect(start, 1, right - page - unit(6), header),
            panel.text,
            *self.text,
            ink,
            DT_LEFT,
        );
        self.label(
            rect(right - page, 1, right, header),
            &panel.page,
            *self.small,
            ink,
            DT_RIGHT,
        );
        if !panel.rows.is_empty() {
            self.fill(rect(edge, header, right, header + 1), rule);
        }
        for (i, item) in panel.rows.iter().enumerate() {
            let top = header + pad + i as i32 * row;
            let bottom = top + row;
            let color = if item.highlighted {
                self.fill(rect(pad, top, width - pad, bottom), highlight);
                selected
            } else {
                ink
            };
            let hint = self.measure(&item.hint, *self.small).min(width * 2 / 5);
            let end = right - hint;
            self.label(
                rect(edge, top, unit(30), bottom),
                item.label,
                *self.small,
                color,
                DT_CENTER,
            );
            self.label(
                rect(unit(40), top, end - unit(8), bottom),
                item.text,
                *self.text,
                color,
                DT_LEFT,
            );
            self.label(
                rect(end, top, right, bottom),
                &item.hint,
                *self.small,
                color,
                DT_RIGHT,
            );
        }
        Ok(())
    }
}

/// Run on an interactive Windows desktop with
/// `cargo test -p hoho-windows native_popup -- --ignored`.
#[cfg(test)]
#[test]
#[ignore = "shows a transient window on the interactive desktop"]
fn native_popup_does_not_activate_and_destroys_its_window() -> Result<()> {
    let mut window = CandidateWindow::default();
    let mut answer = super::tests::answer();
    let previous = unsafe { GetForegroundWindow() };
    window.update(&answer, RECT::default())?;
    let handle = window.hwnd.expect("visible popup");
    let mut rect = RECT::default();
    // SAFETY: update created the handle on the calling thread.
    unsafe {
        GetWindowRect(handle, &mut rect)?;
        assert!(rect.right > rect.left && rect.bottom > rect.top);
        assert!(IsWindowVisible(handle).as_bool());
        assert_eq!(GetForegroundWindow(), previous);
        let style = GetWindowLongW(handle, GWL_EXSTYLE) as u32;
        assert_ne!(style & WS_EX_NOACTIVATE.0, 0);
        assert_ne!(style & WS_EX_TRANSPARENT.0, 0);
    }
    answer.preedit = None;
    answer.input = None;
    answer.candidates.clear();
    window.update(&answer, RECT::default())?;
    assert!(window.hwnd.is_none());
    assert!(!unsafe { IsWindow(Some(handle)) }.as_bool());
    Ok(())
}
