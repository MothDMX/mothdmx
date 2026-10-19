//! Setup → AI Settings: the AI Settings window (OpenAI, OpenRouter or any OpenAI-compatible server) and
//! the background-job helper the AI features use.
//!
//! Settings are saved in the current location (`Show.ai`, keys encrypted by `mothdmx_core::secret`), and
//! every AI feature uses the provider and model chosen here.

use super::assets::{self, Art};
use super::modern;
use super::theme::*;
use super::widgets::tool_window;
use super::App;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, RichText, Sense, Stroke, StrokeKind, Ui};
use mothdmx_core::ai::{self, AiSettings, ModelInfo, Provider};
use serde_json::json;
use std::collections::HashMap;
use std::sync::mpsc;

/// The AI Settings window's connection checks: nothing else may be asked of the model there.
const CONNECTION_TEST: ai::Task = ai::Task {
    name: "setting up MothDMX's AI helper",
    scope: "confirming that the connection works by replying to a short test message from MothDMX's AI Settings window.",
};

/// Work running on a background thread (network calls). Poll it every frame.
pub struct Job<V>(mpsc::Receiver<Result<V, String>>);

impl<V: Send + 'static> Job<V> {
    pub fn spawn(ctx: &egui::Context, f: impl FnOnce() -> Result<V, String> + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
        Job(rx)
    }

    /// The result, once the work is done.
    pub fn poll(&self) -> Option<Result<V, String>> {
        match self.0.try_recv() {
            Ok(r) => Some(r),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("The request stopped unexpectedly.".into())),
        }
    }
}

/// State of the AI Settings window.
pub struct AiUi {
    pub settings: AiSettings,
    /// What is on disk, to save only when something changed.
    saved: AiSettings,
    /// The provider shown in the window (may differ from the one in use until it is set up).
    tab: Provider,
    show_key: bool,
    models: HashMap<Provider, Vec<ModelInfo>>,
    test: Option<(Provider, Job<Vec<ModelInfo>>)>,
    outcome: HashMap<Provider, Result<String, String>>,
    filter: String,
    /// OpenRouter: also list models that can't call tools.
    all_models: bool,
    hello: Option<Job<String>>,
    hello_reply: Option<Result<String, String>>,
    save_error: Option<String>,
    /// The window's tab: the settings, or the AI log.
    pub log: bool,
    /// AI log: show the JSON as sent / received instead of the messages in words.
    raw: bool,
    /// AI log: only calls whose task or service has these words.
    log_filter: String,
}

impl AiUi {
    pub fn new(settings: AiSettings) -> Self {
        Self {
            tab: settings.provider,
            saved: settings.clone(),
            settings,
            show_key: false,
            models: HashMap::new(),
            test: None,
            outcome: HashMap::new(),
            filter: String::new(),
            all_models: false,
            hello: None,
            hello_reply: None,
            save_error: None,
            log: false,
            raw: false,
            log_filter: String::new(),
        }
    }

    fn start_test(&mut self, ctx: &egui::Context, p: Provider) {
        let ep = self.settings.endpoint_for(p);
        self.outcome.remove(&p);
        self.test = Some((
            p,
            Job::spawn(ctx, move || match ai::list_models(&ep) {
                Ok(m) => Ok(m),
                // some local servers have no model list: a tiny chat proves the connection instead
                Err(e) if p == Provider::Custom && !ep.model.is_empty() => {
                    ai::chat(&ep, &CONNECTION_TEST, &[json!({"role": "user", "content": "Reply with OK."})], &[]).map(|_| Vec::new()).map_err(|e2| format!("{e2} (model list: {e})"))
                }
                Err(e) => Err(e),
            }),
        ));
    }

    fn poll(&mut self) {
        if let Some((p, job)) = &self.test {
            let p = *p;
            if let Some(r) = job.poll() {
                self.test = None;
                let cfg = self.settings.config_mut(p);
                match r {
                    Ok(models) => {
                        cfg.verified = true;
                        // keep the chosen model when the server still has it
                        if !models.is_empty() && !models.iter().any(|m| m.id == cfg.model) {
                            cfg.model.clear();
                        }
                        let msg = if models.is_empty() {
                            "Connected. Type the model name your server uses below.".to_string()
                        } else {
                            format!("Connected. {} models available: choose one below.", models.len())
                        };
                        self.outcome.insert(p, Ok(msg));
                        self.models.insert(p, models);
                        if !self.settings.ready() || self.settings.provider == p {
                            self.settings.provider = p;
                        }
                    }
                    Err(e) => {
                        cfg.verified = false;
                        self.outcome.insert(p, Err(e));
                    }
                }
            }
        }
        if let Some(job) = &self.hello {
            if let Some(r) = job.poll() {
                self.hello = None;
                self.hello_reply = Some(r);
            }
        }
    }

    /// Settings of a location that was just opened.
    pub fn load(&mut self, settings: AiSettings) {
        let log = self.log;
        *self = AiUi::new(settings);
        self.log = log;
    }

    /// Something changed and no text box is being typed in, so it's time to save.
    fn needs_save(&self, typing: bool) -> bool {
        self.settings != self.saved && !typing
    }

    fn saved(&mut self, r: Result<(), String>) {
        // after a failure, try again on the next change rather than every frame
        self.saved = self.settings.clone();
        self.save_error = r.err();
    }
}

/// An address that sends the key unencrypted over a network (http:// to a host that isn't on this PC or LAN).
fn insecure_url(url: &str) -> bool {
    let Some(rest) = url.trim().strip_prefix("http://") else { return false };
    let host = rest.split(['/', ':']).next().unwrap_or("");
    let private = host == "localhost"
        || host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host.ends_with(".local")
        || host.strip_prefix("172.").and_then(|r| r.split('.').next()?.parse::<u8>().ok()).is_some_and(|b| (16..=31).contains(&b));
    !private
}

/// Save AI settings into the location when they changed.
fn save_if_changed(app: &mut App, typing: bool) {
    if app.ai.needs_save(typing) {
        let r = app.persist_settings();
        app.ai.saved(r);
    }
}

/// A selectable tile for one provider.
fn provider_tile(ui: &mut Ui, title: &str, sub: &str, selected: bool, in_use: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(232.0, 106.0), Sense::click());
    let fill = if selected { themed(Color32::from_rgb(0xE3, 0xF3, 0xFA)) } else if resp.hovered() { btn_hover() } else { bg() };
    let stroke = if selected { Stroke::new(2.0_f32, TITLE) } else { Stroke::new(1.0_f32, border()) };
    ui.painter().rect(rect, 8.0, fill, stroke, StrokeKind::Inside);
    ui.painter().text(rect.left_top() + vec2(14.0, 20.0), Align2::LEFT_CENTER, title, bold(15.0), ink());
    if in_use {
        let b = egui::Rect::from_min_size(pos2(rect.right() - 64.0, rect.bottom() - 26.0), vec2(54.0, 18.0));
        ui.painter().rect_filled(b, 9.0, TEAL);
        ui.painter().text(b.center(), Align2::CENTER_CENTER, "In use", FontId::proportional(11.0), Color32::WHITE);
    }
    let g = ui.painter().layout(sub.to_string(), FontId::proportional(11.5), themed(Color32::from_gray(90)), rect.width() - 28.0);
    ui.painter().galley(rect.left_top() + vec2(14.0, 36.0), g, ink());
    resp.clicked()
}

fn step_heading(ui: &mut Ui, n: &str, text: &str, enabled: bool) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 12.0, if enabled { TITLE } else { themed(Color32::from_gray(190)) });
        ui.painter().text(r.center(), Align2::CENTER_CENTER, n, bold(13.0), Color32::WHITE);
        ui.label(RichText::new(text).font(bold(16.0)).color(if enabled { ink() } else { themed(Color32::from_gray(150)) }));
    });
}

fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(themed(Color32::from_gray(90))));
}

fn price(p: f64) -> String {
    if p == 0.0 {
        "free".into()
    } else if p < 1.0 {
        format!("${p:.2}/M in")
    } else {
        format!("${p:.1}/M in")
    }
}

pub fn show_settings(app: &mut App, ctx: &egui::Context) {
    app.ai.poll();
    let typing = ctx.wants_keyboard_input();
    save_if_changed(app, typing && app.w.ai.open);
    if !app.w.ai.open {
        return;
    }
    let pic = app.assets.art(ctx, Art::AiConnect);
    let location = app.show_path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let mut st = app.w.ai;
    let a = &mut app.ai;
    tool_window(ctx, "aisettings", "AI Settings", &mut st, vec2(780.0, 700.0), |_| {}, |ui| {
        let mut body = ui.max_rect().shrink2(vec2(16.0, 10.0));
        body.max.y -= 24.0; // footer
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
        // the tabs: settings | the AI log
        let calls = ai::calls();
        cui.horizontal(|ui| {
            if modern::pill_sized(ui, "Settings", !a.log, 110.0).clicked() {
                a.log = false;
            }
            let n = calls.len();
            if modern::pill_sized(ui, &format!("AI log · {n} call{}", if n == 1 { "" } else { "s" }), a.log, 130.0).clicked() {
                a.log = true;
            }
        });
        cui.add_space(6.0);
        if a.log {
            log_page(&mut cui, a, &calls);
            return;
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut cui, |ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(210.0, 134.0), Sense::hover());
                assets::paint_fit(ui.painter(), r, &pic);
                ui.vertical(|ui| {
                    ui.set_width(510.0);
                    ui.add_space(10.0);
                    ui.label(RichText::new("Connect MothDMX to an AI").font(bold(18.0)).color(ink()));
                    ui.label(
                        RichText::new(
                            "The AI helper fills in fixtures from a DMX chart, tests channels with you and explains what to do next. \
                             It needs an AI service: choose one, paste your key, test it, then pick a model.",
                        )
                        .size(13.0),
                    );
                    hint(ui, &format!(
                        "These settings are saved with the location \"{location}\". Your key is saved encrypted: {} MothDMX talks straight to the service you choose; the service charges you for what you use.",
                        if cfg!(windows) { "only your Windows account on this PC can read it." } else { "it can only be read with a private key file on this computer." }
                    ));
                });
            });

            // ---- 1: provider
            step_heading(ui, "1", "Choose an AI service", true);
            ui.horizontal(|ui| {
                for (p, sub) in [
                    (Provider::OpenAi, "The makers of ChatGPT. Needs an API key from platform.openai.com."),
                    (Provider::OpenRouter, "One key for hundreds of models: OpenAI, Anthropic, Google, Meta, Mistral and more."),
                    (Provider::Custom, "LM Studio, Ollama, LocalAI, Groq or your own server that speaks the OpenAI API."),
                ] {
                    let in_use = a.settings.provider == p && a.settings.ready();
                    if provider_tile(ui, p.label(), sub, a.tab == p, in_use) && a.tab != p {
                        a.tab = p;
                        a.filter.clear();
                        a.hello_reply = None;
                    }
                }
            });
            let p = a.tab;
            ui.add_space(4.0);

            // ---- 2: key
            step_heading(ui, "2", if p == Provider::Custom { "Enter the server address and key" } else { "Paste your API key" }, true);
            let mut changed = false;
            match p {
                Provider::OpenAi => {
                    ui.horizontal(|ui| {
                        hint(ui, "Create a key at");
                        ui.hyperlink_to("platform.openai.com/api-keys", "https://platform.openai.com/api-keys");
                        hint(ui, "(it starts with \"sk-\"). Your account needs some credit.");
                    });
                }
                Provider::OpenRouter => {
                    ui.horizontal(|ui| {
                        hint(ui, "Create a key at");
                        ui.hyperlink_to("openrouter.ai/keys", "https://openrouter.ai/keys");
                        hint(ui, "(it starts with \"sk-or-\"). Some models are free; others need credit.");
                    });
                }
                Provider::Custom => {
                    egui::Grid::new("aiurl").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                        ui.label("Server address");
                        let cfg = a.settings.config_mut(p);
                        if cfg.base_url.is_empty() {
                            cfg.base_url = p.default_base_url().into();
                        }
                        changed |= ui.add(egui::TextEdit::singleline(&mut cfg.base_url).desired_width(420.0)).changed();
                        ui.end_row();
                    });
                    hint(ui, "LM Studio: http://localhost:1234/v1   ·   Ollama: http://localhost:11434/v1   ·   The address usually ends in /v1.");
                }
            }
            ui.horizontal(|ui| {
                ui.label(if p == Provider::Custom { "API key (if needed)" } else { "API key" });
                let cfg = a.settings.config_mut(p);
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut cfg.api_key).password(!a.show_key).desired_width(380.0).hint_text("paste your key here"))
                    .changed();
                ui.checkbox(&mut a.show_key, "Show");
            });
            if a.settings.key_lost(p) {
                ui.colored_label(themed(RED), "This location has a key that was saved on another PC or Windows account, so it can't be read here. Paste your key again.");
            }
            if p == Provider::Custom && insecure_url(&a.settings.config(p).base_url) && !a.settings.config(p).api_key.trim().is_empty() {
                ui.colored_label(
                    themed(Color32::from_rgb(0xC0, 0x70, 0x00)),
                    "This address starts with http://, so your key would travel over the internet unencrypted. Use https:// for servers that aren't on your own network.",
                );
            }
            if changed {
                let cfg = a.settings.config_mut(p);
                cfg.verified = false;
                a.models.remove(&p);
                a.outcome.remove(&p);
            }
            ui.horizontal(|ui| {
                let busy = a.test.as_ref().is_some_and(|(tp, _)| *tp == p);
                let can = p == Provider::Custom || !a.settings.config(p).api_key.trim().is_empty();
                if ui.add_enabled(can && !busy, egui::Button::new(RichText::new("Test connection").size(14.0).strong()).min_size(vec2(150.0, 32.0))).clicked() {
                    a.start_test(ui.ctx(), p);
                }
                if busy {
                    ui.spinner();
                    ui.label("Connecting…");
                } else {
                    match a.outcome.get(&p) {
                        Some(Ok(m)) => {
                            ui.colored_label(themed(TEAL), RichText::new(m).strong());
                        }
                        Some(Err(e)) => {
                            ui.add(egui::Label::new(RichText::new(e).color(themed(RED))).wrap());
                        }
                        None if a.settings.config(p).verified && !a.settings.key_lost(p) => {
                            ui.colored_label(themed(TEAL), "This key worked last time.");
                        }
                        None => hint(ui, "Checks the key and fetches the list of models."),
                    }
                }
            });
            ui.add_space(4.0);

            // ---- 3: model
            let verified = a.settings.config(p).verified && !a.settings.key_lost(p);
            step_heading(ui, "3", "Choose the model", verified);
            'model: {
                if !verified {
                    hint(ui, "Test the connection first. Then you can pick the model that all AI features will use.");
                    break 'model;
                }
                // the list isn't saved: fetch it again after a restart
                if !a.models.contains_key(&p) && a.test.is_none() && !a.outcome.contains_key(&p) && !a.settings.key_lost(p) {
                    a.start_test(ui.ctx(), p);
                }
                let models = a.models.get(&p).cloned().unwrap_or_default();
                let cur = a.settings.config(p).model.clone();
                ui.horizontal(|ui| {
                    ui.label("Model in use:");
                    ui.label(RichText::new(if cur.is_empty() { "none yet, pick one" } else { cur.as_str() }).strong().color(if cur.is_empty() { themed(RED) } else { ink() }));
                });
                if models.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label("Model name");
                        let cfg = a.settings.config_mut(p);
                        ui.add(egui::TextEdit::singleline(&mut cfg.model).desired_width(300.0).hint_text("e.g. llama3.1:8b"));
                    });
                    hint(ui, "Use a model that supports \"tools\" (function calling) so the Fixture assistant can fill in the screens.");
                } else {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut a.filter).hint_text("search models").desired_width(240.0));
                        if models.iter().any(|m| m.tools.is_some()) {
                            ui.checkbox(&mut a.all_models, "Also show models that can't use tools");
                        }
                        if ui.button("Refresh list").clicked() {
                            a.start_test(ui.ctx(), p);
                        }
                    });
                    let f = a.filter.to_lowercase();
                    let shown: Vec<&ModelInfo> = models
                        .iter()
                        .filter(|m| a.all_models || m.tools != Some(false))
                        .filter(|m| f.is_empty() || m.id.to_lowercase().contains(&f) || m.name.to_lowercase().contains(&f))
                        .collect();
                    egui::Frame::default().stroke(Stroke::new(1.0_f32, border())).corner_radius(6.0).inner_margin(6.0).show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt(("aimodels", p as u8)).max_height(210.0).auto_shrink([false, true]).show(ui, |ui| {
                            if shown.is_empty() {
                                hint(ui, "No model matches.");
                            }
                            for m in shown.iter().take(400) {
                                ui.horizontal(|ui| {
                                    let sel = m.id == cur;
                                    if ui.selectable_label(sel, RichText::new(&m.name).strong().size(13.0)).clicked() {
                                        let cfg = a.settings.config_mut(p);
                                        cfg.model = m.id.clone();
                                        a.settings.provider = p;
                                        a.hello_reply = None;
                                    }
                                    if m.name != m.id {
                                        hint(ui, &m.id);
                                    }
                                    let mut tags = Vec::new();
                                    if m.vision == Some(true) {
                                        tags.push("reads pictures".to_string());
                                    }
                                    if let Some(pr) = m.price_in {
                                        tags.push(price(pr));
                                    }
                                    if m.tools == Some(false) {
                                        tags.push("no tools".to_string());
                                    }
                                    if !tags.is_empty() {
                                        ui.label(RichText::new(tags.join(" · ")).size(11.0).color(themed(TEAL)));
                                    }
                                });
                            }
                        });
                    });
                    hint(ui, match p {
                        Provider::OpenAi => "Tip: a \"mini\" model is cheap, quick and good enough for the Fixture assistant.",
                        Provider::OpenRouter => "Newest models are at the top. Models that \"read pictures\" can also read a photo of a DMX chart.",
                        Provider::Custom => "Pick a model that supports tools (function calling).",
                    });
                }
                let cfg_model = a.settings.config(p).model.trim().to_string();
                ui.horizontal(|ui| {
                    if a.settings.provider != p && !cfg_model.is_empty() && ui.button(format!("Use {} for AI features", p.label())).clicked() {
                        a.settings.provider = p;
                    }
                    let busy = a.hello.is_some();
                    if ui.add_enabled(!cfg_model.is_empty() && !busy, egui::Button::new("Send a test message")).clicked() {
                        let ep = a.settings.endpoint_for(p);
                        a.hello_reply = None;
                        a.hello = Some(Job::spawn(ui.ctx(), move || {
                            let msgs = [
                                json!({"role": "system", "content": "You are the AI helper in MothDMX, a DMX lighting app for hobbyists. Answer in one short, friendly sentence."}),
                                json!({"role": "user", "content": "Say hello and tell me you're ready to help me set up my lights."}),
                            ];
                            let m = ai::chat(&ep, &CONNECTION_TEST, &msgs, &[])?;
                            Ok(m["content"].as_str().unwrap_or("(the model sent no text)").trim().to_string())
                        }));
                    }
                    if busy {
                        ui.spinner();
                    }
                });
                match &a.hello_reply {
                    Some(Ok(t)) => {
                        egui::Frame::default().fill(themed(Color32::from_rgb(0xE8, 0xF6, 0xEC))).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
                            ui.label(RichText::new(t).size(13.0));
                        });
                    }
                    Some(Err(e)) => {
                        ui.colored_label(themed(RED), e);
                    }
                    None => {}
                }
            }

            // ---- recognising songs (the Auto DJ)
            ui.add_space(8.0);
            step_heading(ui, "4", "Recognise songs from the sound (optional, for the Auto DJ)", true);
            hint(
                ui,
                "When music plays on a phone, a speaker or the TV, nothing tells MothDMX the song's name. AudD (a music recognition \
                 service, like Shazam) names it from a few seconds of sound and says where in the song it is, so the Auto DJ's show \
                 follows its parts and hits on its drops. Without a token, a tested OpenAI key can listen to the words instead.",
            );
            ui.horizontal(|ui| {
                hint(ui, "Get a token at");
                ui.hyperlink_to("dashboard.audd.io", "https://dashboard.audd.io/");
                hint(ui, "(it has a free trial; then it charges per song recognised).");
            });
            ui.horizontal(|ui| {
                ui.label("AudD token");
                ui.add(egui::TextEdit::singleline(&mut a.settings.audd_key).password(!a.show_key).desired_width(380.0).hint_text("paste your AudD API token"));
                ui.checkbox(&mut a.show_key, "Show");
            });
            hint(ui, "Switch it on in the Auto DJ's \"AI at work\" card. Sound is only sent while that switch is on.");
        });
        // footer
        let fr = ui.max_rect();
        let y = fr.bottom() - 4.0;
        let (txt, col) = if let Some(e) = &a.save_error {
            (e.clone(), themed(RED))
        } else if a.settings.ready() {
            (format!("AI features use {}  ·  saved in location \"{location}\"", a.settings.summary()), themed(TEAL))
        } else {
            ("AI features are not set up yet.".to_string(), themed(Color32::from_gray(110)))
        };
        ui.painter().text(pos2(fr.left() + 16.0, y), Align2::LEFT_BOTTOM, txt, FontId::proportional(12.0), col);
    });
    app.w.ai = st;
    if !st.open {
        save_if_changed(app, false);
    }
}

/// "12 s ago", "4 min ago", "2 h ago".
fn ago(at: f64) -> String {
    let s = (ai::now_secs() - at).max(0.0) as u64;
    match s {
        0..=59 => format!("{s} s ago"),
        60..=3599 => format!("{} min ago", s / 60),
        _ => format!("{} h {} min ago", s / 3600, s / 60 % 60),
    }
}

/// "1.2 s", "850 ms".
fn took(ms: u64) -> String {
    if ms >= 1000 {
        format!("{:.1} s", ms as f64 / 1000.0)
    } else {
        format!("{ms} ms")
    }
}

/// Text that can be selected and copied, in a box of its own that scrolls.
fn text_box(ui: &mut Ui, id: impl std::hash::Hash, title: &str, text: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(bold(13.0)).color(ink()));
        if ui.small_button("Copy").on_hover_text("Copy it to the clipboard").clicked() {
            ui.ctx().copy_text(text.to_string());
        }
    });
    egui::Frame::default().fill(page()).stroke(Stroke::new(1.0_f32, card_border())).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt(id).max_height(320.0).auto_shrink([false, true]).show(ui, |ui| {
            let mut t = text;
            ui.add(egui::TextEdit::multiline(&mut t).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).frame(false));
        });
    });
}

/// Setup → AI Settings → AI log: every call MothDMX made to an AI or music service since it started, newest first,
/// with its tokens, time, and what was sent and came back.
fn log_page(ui: &mut Ui, a: &mut AiUi, calls: &[ai::Call]) {
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
    let (tin, tout) = calls.iter().fold((0u64, 0u64), |(i, o), c| (i + c.tokens_in, o + c.tokens_out));
    let cost: f64 = calls.iter().filter_map(|c| c.cost).sum();
    let failed = calls.iter().filter(|c| c.error.is_some()).count();
    ui.label(RichText::new("What the AI did this session").font(bold(18.0)).color(ink()));
    hint(
        ui,
        "Every question MothDMX asked an AI or music service since it started, newest first: what for, the tokens it \
         used, and what was sent and what came back. Keys are never kept here; pictures and sound are left out. It \
         empties when MothDMX closes.",
    );
    let n = calls.len();
    let mut sums = format!("{n} call{} · {tin} tokens in · {tout} tokens out", if n == 1 { "" } else { "s" });
    if cost > 0.0 {
        sums.push_str(&format!(" · ${cost:.4} (where the service says)"));
    }
    if failed > 0 {
        sums.push_str(&format!(" · {failed} failed"));
    }
    ui.label(RichText::new(sums).size(13.0).color(accent_dark()));
    ui.horizontal(|ui| {
        ui.label("Find");
        ui.add(egui::TextEdit::singleline(&mut a.log_filter).desired_width(220.0).hint_text("e.g. tempo, AudD, gpt"));
        ui.add_space(12.0);
        if modern::pill(ui, "In words", !a.raw).on_hover_text("Each message by who said it, and the tools the AI called").clicked() {
            a.raw = false;
        }
        if modern::pill(ui, "Raw JSON", a.raw).on_hover_text("Exactly what was sent and what came back").clicked() {
            a.raw = true;
        }
    });
    ui.add_space(4.0);
    let find = a.log_filter.trim().to_lowercase();
    let shown: Vec<(usize, &ai::Call)> = calls
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, c)| find.is_empty() || c.task.to_lowercase().contains(&find) || c.service.to_lowercase().contains(&find))
        .collect();
    egui::ScrollArea::vertical().id_salt("ai-log").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
        if calls.is_empty() {
            ui.add_space(20.0);
            hint(ui, "No AI calls yet. They show up here as soon as a feature asks the AI (the Fixture Creator's helper, the Auto DJ's song plans, the tempo of a song, recognising songs, gobo pictures...).");
        } else if shown.is_empty() {
            hint(ui, "No calls match.");
        }
        for (i, c) in shown {
            let mut head = format!("{}  ·  {}  ·  {}", c.task, c.service, took(c.ms));
            if c.tokens_in + c.tokens_out > 0 {
                head.push_str(&format!("  ·  {} in / {} out", c.tokens_in, c.tokens_out));
            }
            if let Some(cost) = c.cost {
                head.push_str(&format!("  ·  ${cost:.4}"));
            }
            let colour = if c.error.is_some() { themed(RED) } else { ink() };
            let title = RichText::new(format!("{}   {head}", ago(c.at))).size(13.0).color(colour);
            egui::CollapsingHeader::new(title).id_salt(("ai-call", i, c.at.to_bits())).show(ui, |ui| {
                if let Some(e) = &c.error {
                    ui.colored_label(themed(RED), e);
                }
                if let Some(n) = &c.note {
                    ui.label(RichText::new(n).size(13.0).color(muted()));
                }
                let Some(d) = &c.detail else {
                    hint(ui, "What was sent isn't kept for this call.");
                    return;
                };
                ui.label(RichText::new(&d.url).size(12.0).color(muted()));
                if !d.sent.is_empty() {
                    let sent = if a.raw { d.sent.clone() } else { d.sent_words() };
                    text_box(ui, ("sent", i), "Sent", &sent);
                }
                let reply = if a.raw { d.reply.clone() } else { d.reply_words() };
                text_box(ui, ("reply", i), "Answer", &reply);
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::insecure_url;

    #[test]
    fn plain_http_is_only_flagged_off_the_local_network() {
        for ok in ["https://api.example.com/v1", "http://localhost:1234/v1", "http://127.0.0.1:8765/v1", "http://192.168.1.5:11434/v1", "http://172.20.0.2/v1", "http://nas.local/v1"] {
            assert!(!insecure_url(ok), "{ok}");
        }
        for bad in ["http://api.example.com/v1", "http://172.40.0.1/v1", "http://8.8.8.8:80/v1"] {
            assert!(insecure_url(bad), "{bad}");
        }
    }
}
