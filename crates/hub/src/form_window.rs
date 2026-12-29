//! Fenêtre de boîte de dialogue à formulaire (`DarkDialog`) : curseurs qu'on glisse (ou qu'on clique : la pastille y va),
//! cases à cocher, listes déroulantes, champ de texte, boutons ; Entrée = bouton principal, Échap = annuler,
//! en-tête déplaçable. Le contenu vient de `hub_render::forms`.

use hub_core::primitives::{Point, Rect, Size};
use hub_render::dialog::{close_button, header, Dropdown};
use hub_render::forms::Form;
use hub_render::surface::Surface;
use hub_render::ui::{apply_values, find, slider_value_at, Arranged, Kind, UiState, Value, Values};
use hub_render::Gpu;
use windows::core::{w, Result};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_INSERT,
    VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Event {
    None,
    Redraw,
    /// ✕, Échap, « Annuler »
    Cancel,
    /// bouton cliqué (dont « ok »)
    Button(&'static str),
    /// valeur modifiée par l'utilisateur
    Changed(&'static str),
    /// onglet choisi (son rang)
    Tab(usize),
    /// ligne d'une liste de cases cliquée (liste, rang)
    Row(&'static str, usize),
}

struct Open {
    id: &'static str,
    items: Vec<String>,
    selected: usize,
    hover: Option<usize>,
    at: Point,
    min_width: f64,
    scroll: usize,
}

pub struct FormWindow {
    pub hwnd: HWND,
    surface: Option<Surface>,
    scale: f32,
    pub form: Form,
    pub hub_pages: Vec<Form>,
    pub values: Values,
    state: UiState,
    close_hover: bool,
    slider: Option<&'static str>,
    dropdown: Option<Open>,
    size_px: (u32, u32),
    blink: usize,
    /// champ de texte qui a le clavier : contenu, curseur, sélection
    edit: Option<hub_core::text_edit::Edit>,
    /// barre de saisie allumée (elle clignote)
    blink_on: bool,
    /// sélection à la souris en cours
    selecting: bool,
    /// liste de cases : première ligne affichée, ligne survolée
    list: (usize, Option<usize>),
}

impl FormWindow {
    fn focus_next(&mut self, at: &hub_render::ui::Arranged, reverse: bool) -> Event {
        let body = self.current();
        let ids: Vec<_> = at
            .rects
            .iter()
            .map(|&(id, _)| id)
            .filter(|id| {
                matches!(
                    find(&body, id).map(|n| &n.kind),
                    Some(
                        Kind::Button { enabled: true, .. }
                            | Kind::TextBox { .. }
                            | Kind::SliderValue { .. }
                            | Kind::Check { .. }
                            | Kind::Combo { .. }
                            | Kind::Colors { .. }
                    )
                )
            })
            .collect();
        let n = ids.len();
        if n == 0 {
            return Event::None;
        }
        let i = ids.iter().position(|&id| Some(id) == self.state.focus).map_or(if reverse { n - 1 } else { 0 }, |i| {
            if reverse {
                (i + n - 1) % n
            } else {
                (i + 1) % n
            }
        });
        let id = ids[i];
        self.dropdown = None;
        self.edit = None;
        self.state.focus = Some(id);
        self.sync_edit();
        match &find(&body, id).unwrap().kind {
            Kind::TextBox { text, area, .. } => self.focus_text(id, text, area.is_some(), None),
            Kind::Colors { hex, .. } => self.focus_text(id, hex, false, None),
            _ => {}
        }
        Event::Redraw
    }
    fn control_key(&mut self, key: u16) -> Event {
        let Some(id) = self.state.focus else { return Event::None };
        let body = self.current();
        let Some(n) = find(&body, id) else { return Event::None };
        let delta = match key {
            37 | 40 => -1.,
            38 | 39 => 1.,
            _ => 0.,
        };
        match &n.kind {
            Kind::Button { enabled: true, .. } if matches!(key, 13 | 32) => {
                if id == "cancel" {
                    Event::Cancel
                } else {
                    Event::Button(id)
                }
            }
            Kind::Check { checked, .. } if matches!(key, 13 | 32) => self.set(id, Value::Bool(!checked)),
            Kind::Combo { items, selected } if !items.is_empty() && delta != 0. => {
                let d = if key == 37 || key == 38 { -1 } else { 1 };
                self.set(id, Value::Choice(selected.saturating_add_signed(d).min(items.len() - 1)))
            }
            Kind::SliderValue { value, min, max, unit } if delta != 0. => {
                let step = if matches!(unit, hub_render::ui::Unit::Percent) { 0.01 } else { 1. };
                self.set(id, Value::Num(((value / step).round() * step + delta * step).clamp(*min, *max)))
            }
            _ => Event::None,
        }
    }
    pub fn switch_page(&mut self, index: usize) {
        let Some(page) = self.hub_pages.get(index) else { return };
        self.form = page.clone();
        self.dropdown = None;
        self.slider = None;
        self.selecting = false;
        self.state = UiState::default();
        self.edit = None;
        self.sync_edit();
    }

    pub fn open(owner: HWND, wndproc: WNDPROC, monitor: Rect, scale: f32, form: Form) -> Result<Self> {
        // SAFETY: classe et fenêtre de la boîte de dialogue, détenue par la fenêtre du hub.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSW {
                lpfnWndProc: wndproc,
                hInstance: instance.into(),
                lpszClassName: w!("HubForm"),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                style: CS_DBLCLKS, // double-clic : sélection d'un mot
                ..Default::default()
            };
            RegisterClassW(&class);
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP,
                w!("HubForm"),
                &windows::core::HSTRING::from(form.title.as_str()),
                WS_POPUP,
                monitor.x as i32,
                monitor.y as i32,
                1,
                1,
                Some(owner),
                None,
                Some(instance.into()),
                None,
            )?
        };
        let (size, _) = form.window_layout()?;
        let scale = if form.is_settings() {
            scale
                .min(((monitor.width - 16.) / size.width).max(0.1) as f32)
                .min(((monitor.height - 16.) / if form.title == "Hub" { size.height } else { size.height.max(656.) }).max(0.1) as f32)
        } else {
            scale
        };
        let (w, h) = ((size.width * scale as f64).ceil(), (size.height * scale as f64).ceil());
        // centrée sur le hub (WindowStartupLocation.CenterOwner)
        let (x, y) = (monitor.x + (monitor.width - w) / 2.0, monitor.y + (monitor.height - h) / 2.0);
        // SAFETY: placement de la fenêtre créée ci-dessus.
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x as i32, y as i32, w as i32, h as i32, SWP_NOACTIVATE);
        }
        Ok(Self::new(hwnd, scale, form))
    }
    fn new(hwnd: HWND, scale: f32, form: Form) -> Self {
        FormWindow {
            hwnd,
            surface: None,
            scale,
            form,
            hub_pages: Vec::new(),
            values: Values::default(),
            state: UiState::default(),
            close_hover: false,
            slider: None,
            dropdown: None,
            size_px: (0, 0),
            blink: 0,
            edit: None,
            blink_on: true,
            selecting: false,
            list: (0, None),
        }
    }

    /// Le contenu avec les valeurs déjà changées par l'utilisateur.
    fn current(&self) -> hub_render::ui::Node {
        let mut body = self.form.body.clone();
        apply_values(&mut body, &self.values);
        // Seule la copie affichée perd le curseur. Sa valeur reste disponible à l'enregistrement.
        if !self.hub_pages.is_empty() && matches!(find(&body, "taskbar").map(|n| &n.kind), Some(Kind::Check { checked: false, .. })) {
            if let Kind::Stack { children, .. } = &mut body.kind {
                if let Some(Kind::Tabs { content, .. }) = children.first_mut().map(|n| &mut n.kind) {
                    if let Kind::Stack { children, .. } = &mut content.kind {
                        children.retain(|n| find(n, "offset").is_none());
                    }
                }
            }
        }
        set_list(&mut body, self.list);
        body
    }

    /// Liste de cases du formulaire : (identifiant, nombre de lignes, cadre).
    fn check_list(&self) -> Option<(&'static str, usize, Rect)> {
        let (id, rows) = list_node(&self.current())?;
        let (_, at) = self.layout().ok()?;
        Some((id, rows, at.get(id)?))
    }

    /// Nouvelles lignes (filtre) : la liste repart du haut.
    pub fn reset_list(&mut self) {
        self.list = (0, None);
    }

    fn layout(&self) -> Result<(Size, Arranged)> {
        Form { title: self.form.title.clone(), body: self.current() }.window_layout()
    }

    /// Valeur actuelle d'un élément (celle de l'utilisateur, sinon celle de départ).
    pub fn value(&self, id: &str) -> Option<Value> {
        if !self.hub_pages.is_empty() {
            if let Some(value) = self.values.0.get(id) {
                return Some(value.clone());
            }
        }
        let node = self.current();
        let n = find(&node, id).or_else(|| self.hub_pages.iter().find_map(|page| find(&page.body, id)))?;
        Some(match &n.kind {
            Kind::Slider { value, .. } => Value::Num(*value),
            Kind::Check { checked, .. } => Value::Bool(*checked),
            Kind::Combo { selected, .. } => Value::Choice(*selected),
            Kind::TextBox { text, .. } => Value::Text(text.clone()),
            Kind::SliderValue { value, .. } => Value::Num(*value),
            Kind::Colors { hex, .. } => Value::Text(hex.clone()),
            _ => return None,
        })
    }

    /// Bouton grisé (Entrée ne le déclenche pas).
    pub fn is_disabled(&self, id: &str) -> bool {
        matches!(find(&self.current(), id).map(|n| &n.kind), Some(Kind::Button { enabled: false, .. }))
    }

    pub fn num(&self, id: &str) -> f64 {
        match self.value(id) {
            Some(Value::Num(v)) => v,
            _ => 0.0,
        }
    }
    pub fn flag(&self, id: &str) -> bool {
        matches!(self.value(id), Some(Value::Bool(true)))
    }
    pub fn choice(&self, id: &str) -> usize {
        match self.value(id) {
            Some(Value::Choice(i)) => i,
            _ => 0,
        }
    }
    pub fn text(&self, id: &str) -> String {
        match self.value(id) {
            Some(Value::Text(t)) => t,
            _ => String::new(),
        }
    }

    pub fn draw(&mut self, gpu: &Gpu, paint: &mut dyn FnMut(&str, usize, Rect) -> Result<()>) -> Result<()> {
        let (size, _) = self.layout()?;
        let px = ((size.width * self.scale as f64).ceil() as u32, (size.height * self.scale as f64).ceil() as u32);
        if self.surface.is_none() || px != self.size_px {
            self.surface = None;
            // SAFETY: la fenêtre suit son contenu (SizeToContent).
            unsafe {
                let _ = SetWindowPos(self.hwnd, None, 0, 0, px.0 as i32, px.1 as i32, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            self.surface = Some(Surface::new(gpu, self.hwnd, px.0, px.1, self.scale)?);
            self.size_px = px;
        }
        let form = Form { title: self.form.title.clone(), body: self.current() };
        let (state, close_hover) = (self.state.clone(), self.close_hover);
        let dropdown = self.dropdown.as_ref();
        self.surface.as_ref().expect("créée ci-dessus").frame(gpu, |dc| {
            // SAFETY: fond transparent autour des coins arrondis ; transformation remise après la liste ouverte.
            unsafe { dc.Clear(Some(&windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F::default())) };
            form.draw_window(gpu, &state, close_hover, paint)?;
            if let Some(o) = dropdown {
                let d = Dropdown { items: &o.items, selected: o.selected, hover: o.hover, min_width: o.min_width, scroll: o.scroll };
                // SAFETY: liste dessinée à sa place, transformation remise ensuite.
                unsafe {
                    dc.SetTransform(&windows_numerics::Matrix3x2::translation(o.at.x as f32, o.at.y as f32));
                    let r = hub_render::smoked::scope(form.is_settings(), || d.draw(gpu));
                    dc.SetTransform(&windows_numerics::Matrix3x2::identity());
                    r?;
                }
            }
            Ok(())
        })
    }

    pub fn show(&mut self) {
        // SAFETY: affichage, clavier, et clignotement de la barre de saisie (durée réglée dans Windows).
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
            self.blink = SetTimer(Some(self.hwnd), 1, GetCaretBlinkTime().max(200), None);
        }
    }

    fn dip(&self, lparam: LPARAM) -> Point {
        let s = self.scale as f64;
        Point { x: (lparam.0 & 0xFFFF) as i16 as f64 / s, y: ((lparam.0 >> 16) & 0xFFFF) as i16 as f64 / s }
    }

    fn set(&mut self, id: &'static str, v: Value) -> Event {
        self.values.0.insert(id, v);
        Event::Changed(id)
    }

    /// Nouveau contenu (après un changement qui en recalcule d'autres) ; la saisie en cours est gardée.
    pub fn set_form(&mut self, form: Form) {
        self.dropdown = None;
        if self.state.focus.is_some_and(|id| find(&form.body, id).is_none()) {
            self.state.focus = None;
            self.edit = None;
            self.sync_edit();
        }
        self.form = form;
        self.values.0.clear();
        // le champ qui avait le clavier n'est plus le même (ligne retirée…) : il le rend
        if let (Some(id), Some(e)) = (self.state.focus, &self.edit) {
            if find(&self.form.body, id).is_none() || (self.text(id) != e.text && self.text(id).replace("\r\n", "\n") != e.text) {
                (self.state.focus, self.edit) = (None, None);
                self.sync_edit();
            }
        }
    }

    /// Change une valeur par le programme (ex. un niveau de qualité règle d'un coup plusieurs curseurs).
    pub fn set_value(&mut self, id: &'static str, v: Value) {
        self.values.0.insert(id, v);
    }

    /// Modifie le champ qui a le clavier ; la valeur suit, le curseur reste visible (et ne clignote pas pendant la saisie).
    fn edit_text(&mut self, f: impl FnOnce(&mut hub_core::text_edit::Edit)) -> Event {
        let (Some(id), Some(e)) = (self.state.focus, self.edit.as_mut()) else { return Event::None };
        let before = e.text.clone();
        f(e);
        let changed = e.text != before;
        let text = e.text.clone();
        self.blink_on = true;
        self.sync_edit();
        if changed {
            self.set(id, Value::Text(text))
        } else {
            Event::Redraw
        }
    }

    /// Curseur, sélection et défilement affichés pour le champ qui a le clavier.
    fn sync_edit(&mut self) {
        let Some(e) = &self.edit else {
            (self.state.caret, self.state.selection, self.state.scroll) = (None, None, (0.0, 0.0));
            return;
        };
        self.state.caret = self.blink_on.then_some(e.caret);
        self.state.selection = e.selection();
        if let (Some(id), Ok((_, at))) = (self.state.focus, self.layout()) {
            if let (Some(r), true) = (at.get(id), self.is_text_box(id)) {
                self.state.scroll =
                    hub_render::dialog::edit_scroll(r, &self.shown(&e.text), e.caret, self.state.scroll, 8.0).unwrap_or_default();
            }
        }
    }

    fn is_text_box(&self, id: &str) -> bool {
        matches!(find(&self.current(), id).map(|n| &n.kind), Some(Kind::TextBox { .. }))
    }

    /// Champ masqué (`PasswordBox`) : ni copier ni couper, mesures sur les « ● ».
    fn is_password(&self) -> bool {
        self.state.focus.is_some_and(|id| matches!(find(&self.current(), id).map(|n| &n.kind), Some(Kind::TextBox { password: true, .. })))
    }

    /// Texte tel qu'affiché (masqué pour un mot de passe).
    fn shown(&self, text: &str) -> String {
        if self.is_password() {
            hub_render::ui::mask(text)
        } else {
            text.to_owned()
        }
    }

    /// Le champ prend le clavier (curseur à la fin, ou à `at`).
    fn focus_text(&mut self, id: &'static str, text: &str, multiline: bool, at: Option<usize>) {
        if self.state.focus != Some(id) || self.edit.is_none() {
            self.edit = Some(hub_core::text_edit::Edit::new(text, multiline));
            self.state.scroll = (0.0, 0.0);
        }
        self.state.focus = Some(id);
        if let (Some(e), Some(i)) = (self.edit.as_mut(), at) {
            e.move_to(i, false);
        }
        self.blink_on = true;
        self.sync_edit();
    }

    /// Caractère sous la souris dans le champ qui a le clavier.
    fn text_hit(&self, p: Point) -> Option<usize> {
        let (id, e) = (self.state.focus?, self.edit.as_ref()?);
        let (_, at) = self.layout().ok()?;
        hub_render::dialog::edit_hit(at.get(id)?, &self.shown(&e.text), p, self.state.scroll, 8.0).ok()
    }

    /// Raccourcis d'un champ de texte ; `None` : touche non traitée ici.
    fn edit_key(&mut self, key: u16) -> Option<Event> {
        self.edit.as_ref()?;
        // SAFETY: lecture de l'état du clavier.
        let (ctrl, shift) = unsafe { (GetKeyState(VK_CONTROL.0 as i32) < 0, GetKeyState(VK_SHIFT.0 as i32) < 0) };
        let multiline = self.edit.as_ref().is_some_and(|e| e.multiline);
        Some(match key {
            k if k == VK_BACK.0 => self.edit_text(|e| e.backspace(ctrl)),
            k if k == VK_DELETE.0 && shift => return self.edit_key_cut(),
            k if k == VK_DELETE.0 => self.edit_text(|e| e.delete(ctrl)),
            k if k == VK_LEFT.0 => self.edit_text(|e| e.left(shift, ctrl)),
            k if k == VK_RIGHT.0 => self.edit_text(|e| e.right(shift, ctrl)),
            k if k == VK_HOME.0 => self.edit_text(|e| e.home(shift, ctrl)),
            k if k == VK_END.0 => self.edit_text(|e| e.end(shift, ctrl)),
            k if k == VK_UP.0 && multiline => self.edit_text(|e| e.vertical(-1, shift)),
            k if k == VK_DOWN.0 && multiline => self.edit_text(|e| e.vertical(1, shift)),
            k if k == VK_RETURN.0 && multiline => self.edit_text(|e| e.insert("\n")),
            k if k == b'A' as u16 && ctrl => self.edit_text(|e| e.select_all()),
            k if ((k == b'C' as u16 && ctrl) || (k == VK_INSERT.0 && ctrl)) && self.is_password() => Event::None,
            k if (k == b'C' as u16 && ctrl) || (k == VK_INSERT.0 && ctrl) => {
                let t = self.edit.as_ref().map(|e| e.selected_text()).unwrap_or_default();
                if !t.is_empty() {
                    hub_sys::clipboard::set_text(&t);
                }
                Event::None
            }
            k if k == b'X' as u16 && ctrl => return self.edit_key_cut(),
            k if (k == b'V' as u16 && ctrl) || (k == VK_INSERT.0 && shift) => match hub_sys::clipboard::get_text() {
                Some(t) => self.edit_text(|e| e.insert(&t)),
                None => Event::None,
            },
            _ => return None,
        })
    }

    fn edit_key_cut(&mut self) -> Option<Event> {
        if self.is_password() {
            return Some(Event::None);
        }
        let t = self.edit.as_ref()?.selected_text();
        if t.is_empty() {
            return Some(Event::None);
        }
        hub_sys::clipboard::set_text(&t);
        Some(self.edit_text(|e| e.insert("")))
    }

    /// Message reçu par la fenêtre ; `None` : traitement par défaut de Windows.
    pub fn handle(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Result<Event>> {
        let (size, at) = match self.layout() {
            Ok(l) => l,
            Err(e) => return Some(Err(e)),
        };
        Some(Ok(match msg {
            WM_TIMER => {
                if self.edit.is_none() {
                    return Some(Ok(Event::None));
                }
                // barre de saisie qui clignote (sa place ne change pas)
                self.blink_on = !self.blink_on;
                self.state.caret = self.edit.as_ref().filter(|_| self.blink_on).map(|e| e.caret);
                Event::Redraw
            }
            WM_CHAR => {
                let Some(ch) = char::from_u32(wparam.0 as u32).filter(|c| !c.is_control()) else { return Some(Ok(Event::None)) };
                self.edit_text(|e| e.insert(&ch.to_string()))
            }
            WM_KEYDOWN => match wparam.0 as u16 {
                // SAFETY: lecture de l’état du clavier sur le fil de la fenêtre.
                9 if self.form.is_settings() && unsafe { GetKeyState(VK_CONTROL.0 as i32) < 0 } => {
                    if let Some(Kind::Tabs { selected, titles, .. }) = find(&self.form.body, "tabs").map(|n| &n.kind) {
                        let count = titles.len();
                        // SAFETY: même fil.
                        let delta = if unsafe { GetKeyState(VK_SHIFT.0 as i32) < 0 } { count - 1 } else { 1 };
                        Event::Tab((selected + delta) % count)
                    } else {
                        Event::None
                    }
                }
                // SAFETY: lecture de Maj sur le fil de la fenêtre.
                9 if self.form.is_settings() => self.focus_next(&at, unsafe { GetKeyState(VK_SHIFT.0 as i32) < 0 }),
                13 | 32 | 37..=40 if self.form.is_settings() && self.state.focus.is_some() && self.edit.is_none() => {
                    self.control_key(wparam.0 as u16)
                }
                k if k == VK_ESCAPE.0 => {
                    if self.dropdown.take().is_some() {
                        Event::Redraw
                    } else {
                        Event::Cancel
                    }
                }
                k if k == VK_RETURN.0 && !self.edit.as_ref().is_some_and(|e| e.multiline) => Event::Button("ok"), // bouton principal (IsDefault)
                k => match self.edit_key(k) {
                    Some(e) => e,
                    None => Event::None,
                },
            },
            WM_MOUSEMOVE if self.selecting => {
                let p = self.dip(lparam);
                match self.text_hit(p) {
                    Some(i) => self.edit_text(|e| e.move_to(i, true)),
                    None => Event::None,
                }
            }
            WM_MOUSEMOVE => {
                let p = self.dip(lparam);
                if let Some((_, rows, r)) = self.check_list() {
                    let hover = hub_render::ui::check_list_row(rows, self.list.0, r, p);
                    if hover != self.list.1 {
                        self.list.1 = hover;
                        return Some(Ok(Event::Redraw));
                    }
                }
                if let Some(id) = self.slider {
                    let Some(r) = at.get(id) else { return Some(Ok(Event::None)) };
                    let (min, max, r) = slider_track(&self.current(), id, r);
                    return Some(Ok(self.set(id, Value::Num(slider_value_at(r, min, max, p.x)))));
                }
                if let Some(o) = &mut self.dropdown {
                    let d = Dropdown { items: &o.items, selected: o.selected, hover: None, min_width: o.min_width, scroll: o.scroll };
                    let hover = d.item_at(Point { x: p.x - o.at.x, y: p.y - o.at.y });
                    if hover != o.hover {
                        o.hover = hover;
                        return Some(Ok(Event::Redraw));
                    }
                    return Some(Ok(Event::None));
                }
                let (hover, close) = (at.hit(p), close_button(size).contains(p));
                if (hover, close) == (self.state.hover, self.close_hover) {
                    Event::None
                } else {
                    (self.state.hover, self.close_hover) = (hover, close);
                    Event::Redraw
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                if self.edit.is_none() {
                    self.state.focus = None;
                }
                let p = self.dip(lparam);
                if let Some(o) = self.dropdown.take() {
                    // un clic dans la liste choisit ; ailleurs, il la ferme seulement
                    let d = Dropdown { items: &o.items, selected: o.selected, hover: None, min_width: o.min_width, scroll: o.scroll };
                    return Some(Ok(match d.item_at(Point { x: p.x - o.at.x, y: p.y - o.at.y }) {
                        Some(i) => self.set(o.id, Value::Choice(i)),
                        None => Event::Redraw,
                    }));
                }
                if close_button(size).contains(p) {
                    return Some(Ok(Event::Cancel));
                }
                let Some(id) = at.hit(p) else {
                    if header(size).contains(p) {
                        // SAFETY: déplacement natif de la fenêtre par son en-tête (DragMove).
                        unsafe {
                            let _ = ReleaseCapture();
                            SendMessageW(self.hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0)));
                        }
                    }
                    return Some(Ok(Event::None));
                };
                if let Some(k) = hub_render::settings::NAV.iter().position(|&a| a == id) {
                    return Some(Ok(Event::Tab(k)));
                }
                if let Some(k) = hub_render::settings::MODES.iter().position(|&a| a == id) {
                    return Some(Ok(self.set("mode", Value::Choice(k + 1))));
                }
                let node = self.current();
                // pastille de couleur : sa valeur va dans le champ « #RRGGBB » de son choix de couleur
                if let Some(k) = hub_render::ui::DOTS.iter().position(|d| *d == id) {
                    if let Some((cid, palette)) = colors_node(&node) {
                        return Some(Ok(self.set(cid, Value::Text(palette[k].to_owned()))));
                    }
                }
                // élément sans nœud propre (bouton à bascule…) : c'est un bouton
                let Some(n) = find(&node, id) else { return Some(Ok(Event::Button(id))) };
                match &n.kind {
                    Kind::Slider { min, max, .. } => {
                        self.slider = Some(id);
                        // SAFETY: la fenêtre garde la souris pendant le glisser.
                        unsafe {
                            SetCapture(self.hwnd);
                        }
                        let r = at.get(id).unwrap_or_default();
                        self.set(id, Value::Num(slider_value_at(r, *min, *max, p.x)))
                    }
                    Kind::SliderValue { .. } => {
                        self.slider = Some(id);
                        // SAFETY: la fenêtre garde la souris pendant le glisser.
                        unsafe {
                            SetCapture(self.hwnd);
                        }
                        let (min, max, r) = slider_track(&node, id, at.get(id).unwrap_or_default());
                        self.set(id, Value::Num(slider_value_at(r, min, max, p.x)))
                    }
                    Kind::Colors { hex, .. } => {
                        self.focus_text(id, hex, false, None);
                        Event::Redraw
                    }
                    Kind::Check { checked, .. } => self.set(id, Value::Bool(!checked)),
                    Kind::Tabs { titles, .. } => {
                        // en-tête : le titre sous la souris
                        let r = at.get(id).unwrap_or_default();
                        if p.y > r.y + hub_render::ui::tab_header_height() {
                            return Some(Ok(Event::None));
                        }
                        let mut x = r.x + 16.0;
                        for (k, t) in titles.iter().enumerate() {
                            let w = hub_render::text::measure(t, &hub_render::dialog::style(13.0, 400, hub_render::dialog::TEXT))
                                .map_or(0.0, |m| m.0);
                            if p.x >= x && p.x <= x + w {
                                return Some(Ok(Event::Tab(k)));
                            }
                            x += w + 18.0;
                        }
                        Event::None
                    }
                    Kind::Combo { items, selected } => {
                        let r = at.get(id).unwrap_or_default();
                        let probe = Dropdown { items, selected: *selected, hover: None, min_width: r.width, scroll: 0 };
                        // la valeur choisie est visible à l'ouverture
                        let scroll = selected.saturating_sub(probe.visible() / 2).min(probe.max_scroll());
                        self.dropdown = Some(Open {
                            id,
                            items: items.clone(),
                            selected: *selected,
                            hover: None,
                            at: {
                                let menu = probe.size();
                                if !self.form.is_settings() {
                                    Point { x: r.x, y: r.bottom() + 4. }
                                } else {
                                    let below = r.bottom() + 4.;
                                    let y = if below + menu.height <= size.height - 8. {
                                        below
                                    } else {
                                        (r.y - menu.height - 4.).max(8.).min((size.height - menu.height - 8.).max(8.))
                                    };
                                    Point { x: r.x.min(size.width - menu.width - 8.).max(8.), y }
                                }
                            },
                            min_width: r.width,
                            scroll,
                        });
                        Event::Redraw
                    }
                    Kind::TextBox { text, area, .. } => {
                        // SAFETY: lecture de l'état du clavier.
                        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) < 0 };
                        let had = self.state.focus == Some(id) && self.edit.is_some();
                        self.focus_text(id, text, area.is_some(), None);
                        if let Some(i) = self.text_hit(p) {
                            let double = msg == WM_LBUTTONDBLCLK;
                            if let Some(e) = self.edit.as_mut() {
                                if double {
                                    e.select_word(i);
                                } else {
                                    e.move_to(i, shift && had);
                                }
                            }
                            self.selecting = !double;
                            // SAFETY: la fenêtre garde la souris pendant la sélection.
                            unsafe {
                                SetCapture(self.hwnd);
                            }
                            self.sync_edit();
                        }
                        Event::Redraw
                    }
                    Kind::Button { enabled: true, .. } if id == "cancel" => Event::Cancel,
                    Kind::Button { enabled: true, .. } => Event::Button(id),
                    Kind::Paint { .. } => Event::Button(id),
                    Kind::IconButton { .. } => Event::Button(id),
                    Kind::CheckList { rows, .. } => {
                        match hub_render::ui::check_list_row(rows.len(), self.list.0, at.get(id).unwrap_or_default(), p) {
                            Some(k) => Event::Row(id, k),
                            None => Event::None,
                        }
                    }
                    _ => Event::None,
                }
            }
            WM_LBUTTONUP => {
                if std::mem::take(&mut self.selecting) || self.slider.take().is_some() {
                    // SAFETY: fin du glisser.
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                }
                Event::None
            }
            WM_MOUSEWHEEL if self.dropdown.is_none() => {
                // liste de cases : 3 lignes par cran (défilement logique de WPF)
                let Some((_, rows, r)) = self.check_list() else { return Some(Ok(Event::None)) };
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let (_, max, _) = hub_render::ui::check_list_metrics(rows, r);
                let to = (self.list.0 as i32 - delta.signum() * 3).clamp(0, max as i32) as usize;
                if to == self.list.0 {
                    return Some(Ok(Event::None));
                }
                self.list = (to, None);
                Event::Redraw
            }
            WM_MOUSEWHEEL => {
                let Some(o) = &mut self.dropdown else { return Some(Ok(Event::None)) };
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let max =
                    Dropdown { items: &o.items, selected: o.selected, hover: None, min_width: o.min_width, scroll: o.scroll }.max_scroll();
                o.scroll = (o.scroll as i32 - delta.signum() * 3).clamp(0, max as i32) as usize;
                o.hover = None;
                Event::Redraw
            }
            WM_CLOSE => Event::Cancel,
            _ => return None,
        }))
    }

    pub fn destroy(self) {
        // SAFETY: fermeture de la fenêtre créée par open.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), self.blink);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Bornes et piste d'un curseur (celle d'un curseur avec valeur laisse 44 à droite pour le texte).
fn slider_track(n: &hub_render::ui::Node, id: &str, r: Rect) -> (f64, f64, Rect) {
    match find(n, id).map(|n| &n.kind) {
        Some(Kind::Slider { min, max, .. }) => (*min, *max, r),
        Some(Kind::SliderValue { min, max, .. }) => (*min, *max, Rect { width: r.width - if id == "offset" { 64. } else { 44. }, ..r }),
        _ => (0.0, 1.0, r),
    }
}

/// Le choix de couleur du formulaire : son identifiant et ses couleurs.
fn colors_node(n: &hub_render::ui::Node) -> Option<(&'static str, Vec<&'static str>)> {
    match &n.kind {
        Kind::Colors { palette, .. } => Some((n.id, palette.clone())),
        Kind::Stack { children, .. } => children.iter().find_map(colors_node),
        Kind::Tabs { content, .. } | Kind::Line { control: content, .. } => colors_node(content),
        _ => None,
    }
}

fn list_node(n: &hub_render::ui::Node) -> Option<(&'static str, usize)> {
    match &n.kind {
        Kind::CheckList { rows, .. } => Some((n.id, rows.len())),
        Kind::Stack { children, .. } => children.iter().find_map(list_node),
        Kind::Tabs { content, .. } | Kind::Line { control: content, .. } => list_node(content),
        _ => None,
    }
}

fn set_list(n: &mut hub_render::ui::Node, state: (usize, Option<usize>)) {
    match &mut n.kind {
        Kind::CheckList { scroll, hover, rows, .. } => {
            *scroll = state.0.min(rows.len());
            *hover = state.1;
        }
        Kind::Stack { children, .. } => children.iter_mut().for_each(|c| set_list(c, state)),
        Kind::Tabs { content, .. } | Kind::Line { control: content, .. } => set_list(content, state),
        _ => {}
    }
}

#[cfg(test)]
mod hub_tests {
    use super::*;
    #[test]
    fn taskbar_offset_survives_hiding() {
        let pages = hub_render::settings::hub_pages(&Default::default(), false, "dev", None);
        let mut f = FormWindow::new(HWND::default(), 1., pages[0].clone());
        f.hub_pages = pages;
        f.set_value("offset", Value::Num(94.));
        f.set_value("taskbar", Value::Bool(false));
        assert!(find(&f.current(), "offset").is_none());
        assert_eq!(f.num("offset"), 94.);
        f.set_value("taskbar", Value::Bool(true));
        assert!(find(&f.current(), "offset").is_some());
    }
    #[test]
    fn keyboard_steps_and_focus() {
        let pages = hub_render::settings::hub_pages(&Default::default(), false, "dev", None);
        let mut f = FormWindow::new(HWND::default(), 1., pages[1].clone());
        let (_, at) = f.layout().unwrap();
        f.focus_next(&at, false);
        assert_eq!(f.state.focus, Some("clearGlass"));
        f.focus_next(&at, true);
        assert_eq!(f.state.focus, Some("ok"));
        f.state.focus = Some("opacity");
        f.control_key(39);
        assert!((f.num("opacity") - 0.51).abs() < 0.001);
    }
    #[test]
    fn edits_survive_switching_until_dialog_is_discarded() {
        let settings = hub_core::HubSettings::default();
        let open = || {
            let pages = hub_render::settings::hub_pages(&settings, false, "dev", None);
            let mut f = FormWindow::new(HWND::default(), 1., pages[0].clone());
            f.hub_pages = pages;
            f
        };
        let mut f = open();
        f.set_value("hotkey", Value::Text("Win+Alt+L".into()));
        f.switch_page(1);
        f.set_value("blur", Value::Num(73.));
        f.switch_page(2);
        f.set_value("onlineLyrics", Value::Bool(false));
        f.switch_page(3);
        assert_eq!(f.text("hotkey"), "Win+Alt+L");
        assert_eq!(f.num("blur"), 73.);
        assert_eq!(f.num("opacity"), settings.glass_opacity);
        assert!(!f.flag("onlineLyrics"));
        f.switch_page(1);
        assert!(matches!(find(&f.current(), "blur").unwrap().kind, Kind::SliderValue { value: 73., .. }));
        drop(f);
        assert_eq!(open().num("blur"), settings.blur_radius);
    }
}
