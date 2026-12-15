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
    ReleaseCapture, SetCapture, SetFocus, VK_BACK, VK_DELETE, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT,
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
}

struct Open {
    id: &'static str,
    items: Vec<String>,
    selected: usize,
    hover: Option<usize>,
    at: Point,
    min_width: f64,
}

pub struct FormWindow {
    pub hwnd: HWND,
    surface: Option<Surface>,
    scale: f32,
    pub form: Form,
    pub values: Values,
    state: UiState,
    close_hover: bool,
    slider: Option<&'static str>,
    dropdown: Option<Open>,
    size_px: (u32, u32),
    blink: usize,
}

impl FormWindow {
    pub fn open(owner: HWND, wndproc: WNDPROC, monitor: Rect, scale: f32, form: Form) -> Result<Self> {
        // SAFETY: classe et fenêtre de la boîte de dialogue, détenue par la fenêtre du hub.
        let hwnd = unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSW {
                lpfnWndProc: wndproc,
                hInstance: instance.into(),
                lpszClassName: w!("HubForm"),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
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
        let (size, _) = form.layout()?;
        let (w, h) = ((size.width * scale as f64).ceil(), (size.height * scale as f64).ceil());
        // centrée sur le hub (WindowStartupLocation.CenterOwner)
        let (x, y) = (monitor.x + (monitor.width - w) / 2.0, monitor.y + (monitor.height - h) / 2.0);
        // SAFETY: placement de la fenêtre créée ci-dessus.
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x as i32, y as i32, w as i32, h as i32, SWP_NOACTIVATE);
        }
        Ok(FormWindow {
            hwnd,
            surface: None,
            scale,
            form,
            values: Values::default(),
            state: UiState::default(),
            close_hover: false,
            slider: None,
            dropdown: None,
            size_px: (0, 0),
            blink: 0,
        })
    }

    /// Le contenu avec les valeurs déjà changées par l'utilisateur.
    fn current(&self) -> hub_render::ui::Node {
        let mut body = self.form.body.clone();
        apply_values(&mut body, &self.values);
        body
    }

    fn layout(&self) -> Result<(Size, Arranged)> {
        Form { title: self.form.title.clone(), body: self.current() }.layout()
    }

    /// Valeur actuelle d'un élément (celle de l'utilisateur, sinon celle de départ).
    pub fn value(&self, id: &str) -> Option<Value> {
        let node = self.current();
        let n = find(&node, id)?;
        Some(match &n.kind {
            Kind::Slider { value, .. } => Value::Num(*value),
            Kind::Check { checked, .. } => Value::Bool(*checked),
            Kind::Combo { selected, .. } => Value::Choice(*selected),
            Kind::TextBox { text } => Value::Text(text.clone()),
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

    pub fn draw(&mut self, gpu: &Gpu, paint: &mut dyn FnMut(&str, Rect) -> Result<()>) -> Result<()> {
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
            form.draw(gpu, &state, close_hover, paint)?;
            if let Some(o) = dropdown {
                let d = Dropdown { items: &o.items, selected: o.selected, hover: o.hover, min_width: o.min_width };
                // SAFETY: liste dessinée à sa place, transformation remise ensuite.
                unsafe {
                    dc.SetTransform(&windows_numerics::Matrix3x2::translation(o.at.x as f32, o.at.y as f32));
                    let r = d.draw(gpu);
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

    /// Change une valeur par le programme (ex. un niveau de qualité règle d'un coup plusieurs curseurs).
    pub fn set_value(&mut self, id: &'static str, v: Value) {
        self.values.0.insert(id, v);
    }

    fn edit_text(&mut self, f: impl FnOnce(&mut String, &mut usize)) -> Event {
        let Some(id) = self.state.focus else { return Event::None };
        let mut t = self.text(id);
        let mut caret = self.state.caret.unwrap_or(t.chars().count());
        f(&mut t, &mut caret);
        self.state.caret = Some(caret);
        self.set(id, Value::Text(t))
    }

    /// Message reçu par la fenêtre ; `None` : traitement par défaut de Windows.
    pub fn handle(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Result<Event>> {
        let (size, at) = match self.layout() {
            Ok(l) => l,
            Err(e) => return Some(Err(e)),
        };
        Some(Ok(match msg {
            WM_TIMER => {
                if self.state.focus.is_none() {
                    return Some(Ok(Event::None));
                }
                // barre de saisie qui clignote
                self.state.caret = match self.state.caret {
                    Some(_) => None,
                    None => Some(self.text(self.state.focus.unwrap_or_default()).chars().count()),
                };
                Event::Redraw
            }
            WM_CHAR => {
                let Some(ch) = char::from_u32(wparam.0 as u32).filter(|c| !c.is_control()) else { return Some(Ok(Event::None)) };
                self.edit_text(|t, caret| {
                    let i = t.char_indices().nth(*caret).map_or(t.len(), |(i, _)| i);
                    t.insert(i, ch);
                    *caret += 1;
                })
            }
            WM_KEYDOWN => match wparam.0 as u16 {
                k if k == VK_ESCAPE.0 => {
                    if self.dropdown.take().is_some() {
                        Event::Redraw
                    } else {
                        Event::Cancel
                    }
                }
                k if k == VK_RETURN.0 => Event::Button("ok"), // bouton principal (IsDefault)
                k if k == VK_BACK.0 => self.edit_text(|t, caret| {
                    if *caret > 0 {
                        *caret -= 1;
                        if let Some((i, _)) = t.char_indices().nth(*caret) {
                            t.remove(i);
                        }
                    }
                }),
                k if k == VK_DELETE.0 => self.edit_text(|t, caret| {
                    if let Some((i, _)) = t.char_indices().nth(*caret) {
                        t.remove(i);
                    }
                }),
                k if k == VK_LEFT.0 => self.edit_text(|_, caret| *caret = caret.saturating_sub(1)),
                k if k == VK_RIGHT.0 => self.edit_text(|t, caret| *caret = (*caret + 1).min(t.chars().count())),
                k if k == VK_HOME.0 => self.edit_text(|_, caret| *caret = 0),
                k if k == VK_END.0 => self.edit_text(|t, caret| *caret = t.chars().count()),
                _ => Event::None,
            },
            WM_MOUSEMOVE => {
                let p = self.dip(lparam);
                if let Some(id) = self.slider {
                    let Some(r) = at.get(id) else { return Some(Ok(Event::None)) };
                    let (min, max, r) = slider_track(&self.current(), id, r);
                    return Some(Ok(self.set(id, Value::Num(slider_value_at(r, min, max, p.x)))));
                }
                if let Some(o) = &mut self.dropdown {
                    let d = Dropdown { items: &o.items, selected: o.selected, hover: None, min_width: o.min_width };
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
            WM_LBUTTONDOWN => {
                let p = self.dip(lparam);
                if let Some(o) = self.dropdown.take() {
                    // un clic dans la liste choisit ; ailleurs, il la ferme seulement
                    let d = Dropdown { items: &o.items, selected: o.selected, hover: None, min_width: o.min_width };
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
                let node = self.current();
                // pastille de couleur : sa valeur va dans le champ « #RRGGBB » de son choix de couleur
                if let Some(k) = hub_render::ui::DOTS.iter().position(|d| *d == id) {
                    if let Some((cid, palette)) = colors_node(&node) {
                        return Some(Ok(self.set(cid, Value::Text(palette[k].to_owned()))));
                    }
                }
                let Some(n) = find(&node, id) else { return Some(Ok(Event::None)) };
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
                        self.state.focus = Some(id);
                        self.state.caret = Some(hex.chars().count());
                        Event::Redraw
                    }
                    Kind::Check { checked, .. } => self.set(id, Value::Bool(!checked)),
                    Kind::Combo { items, selected } => {
                        let r = at.get(id).unwrap_or_default();
                        self.dropdown = Some(Open {
                            id,
                            items: items.clone(),
                            selected: *selected,
                            hover: None,
                            at: Point { x: r.x, y: r.bottom() + 4.0 },
                            min_width: r.width,
                        });
                        Event::Redraw
                    }
                    Kind::TextBox { text } => {
                        self.state.focus = Some(id);
                        self.state.caret = Some(text.chars().count());
                        Event::Redraw
                    }
                    Kind::Button { enabled: true, .. } if id == "cancel" => Event::Cancel,
                    Kind::Button { enabled: true, .. } => Event::Button(id),
                    Kind::Paint { .. } => Event::Button(id),
                    _ => Event::None,
                }
            }
            WM_LBUTTONUP => {
                if self.slider.take().is_some() {
                    // SAFETY: fin du glisser.
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                }
                Event::None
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
        Some(Kind::SliderValue { min, max, .. }) => (*min, *max, Rect { width: r.width - 44.0, ..r }),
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
