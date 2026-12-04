// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
//
// Ported from OmniRig, Main.pas and Main.dfm
// Copyright (c) 2003 Alex Shovkoplyas, VE3NEA, ve3nea@dxatlas.com

//! The "Omni-Rig Settings" window: the pages RIG 1, RIG 2 and About with the
//! fields of the original, in a light and in a dark theme.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

use eframe::egui::{
    self, Align, Color32, ComboBox, DragValue, Layout, RichText, TextureHandle, ThemePreference, ViewportBuilder,
    ViewportCommand,
};
use eframe::egui_wgpu::{self, wgpu};
use omnirig::settings::{
    BAUD_RATES, DATA_BITS, DTR_MODES, PARITIES, POLL_MS_RANGE, RTS_MODES, STOP_BITS, TIMEOUT_MS_RANGE,
};
use omnirig::{RigSettings, RigStatus, omni};

use crate::app::{Command, OMNIRIG_VERSION, Shared};
use crate::config;

/// The logo of the blog of the owner.
const LOGO: &[u8] = include_bytes!("../../../assets/logo-256.png");
const CALLSIGN: &str = "UR3PKI";
const SIZE: [f32; 2] = [340.0, 568.0];
const FIELD_WIDTH: f32 = 190.0;
const ABOUT: usize = 2;

/// How the window was closed.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// by its buttons: the program goes on
    Closed,
    /// the program is to end
    Exit,
}

/// A picture of the window that the command line asks for.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub file: PathBuf,
    /// the page to show, from 0
    pub tab: usize,
    pub dark: Option<bool>,
}

/// Shows the window until it is closed. `Main.pas, TMainForm.FormShow` to
/// `FormHide`.
///
/// The window tries the graphics interfaces in turn: first the one that wgpu
/// chooses, which on Windows is Direct3D 12, with its software renderer where
/// there is no graphics card, then Vulkan, then OpenGL. Under wine Direct3D 12
/// fails where the other two work.
pub fn run(shared: &Arc<Shared>, commands: &Receiver<Command>, picture: Option<&Picture>) -> eframe::Result<Outcome> {
    let mut viewport = ViewportBuilder::default()
        .with_title("Omni-Rig Settings")
        .with_inner_size(SIZE)
        .with_resizable(false)
        .with_maximize_button(false);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(LOGO) {
        viewport = viewport.with_icon(Arc::new(icon));
    }
    let mut outcome = Outcome::Closed;
    let mut result = Ok(());
    for backends in [None, Some(wgpu::Backends::VULKAN), Some(wgpu::Backends::GL)] {
        let mut setup = egui_wgpu::WgpuSetupCreateNew::default();
        if let Some(backends) = backends {
            setup.instance_descriptor.backends = backends;
        }
        let mut options = eframe::NativeOptions {
            viewport: viewport.clone(),
            centered: true,
            run_and_return: true,
            ..Default::default()
        };
        options.wgpu_options.wgpu_setup = egui_wgpu::WgpuSetup::CreateNew(setup);
        let mut opened = false;
        result = eframe::run_native(
            "omnirig",
            options,
            Box::new(|creation| {
                opened = true;
                Ok(Box::new(Window::new(&creation.egui_ctx, shared, commands, picture, &mut outcome)))
            }),
        );
        shared.set_window(None);
        match &result {
            Err(error) if !opened => shared.log(&format!("{{!}}The settings window did not open: {error}")),
            _ => break,
        }
    }
    result.map(|()| outcome)
}

struct Window<'a> {
    shared: &'a Arc<Shared>,
    commands: &'a Receiver<Command>,
    outcome: &'a mut Outcome,
    picture: Option<&'a Picture>,
    frames: u32,
    logo: TextureHandle,
    theme: ThemePreference,
    /// `TabControl1.TabIndex`
    tab: usize,
    /// `Sett1` and `Sett2` as the controls show them
    settings: [RigSettings; 2],
    rig_types: Vec<String>,
    ports: Vec<String>,
}

impl<'a> Window<'a> {
    /// `Main.pas, TMainForm.FormShow`: the first page, with the settings that
    /// the rigs have now.
    fn new(
        context: &egui::Context,
        shared: &'a Arc<Shared>,
        commands: &'a Receiver<Command>,
        picture: Option<&'a Picture>,
        outcome: &'a mut Outcome,
    ) -> Window<'a> {
        let (settings, rig_types) = {
            let mut omni_rig = omni::lock(&shared.omni_rig);
            omni_rig.settings_from_rigs();
            let rig_types = omni_rig.rig_types.names().map(str::to_string).collect();
            ([omni_rig.sett1.clone(), omni_rig.sett2.clone()], rig_types)
        };
        let theme = match picture.and_then(|picture| picture.dark) {
            Some(dark) => {
                if dark {
                    ThemePreference::Dark
                } else {
                    ThemePreference::Light
                }
            }
            None => match config::load(&shared.ini_path).read_string("General", "Theme", "").as_str() {
                "Light" => ThemePreference::Light,
                "Dark" => ThemePreference::Dark,
                _ => ThemePreference::System,
            },
        };
        context.set_theme(theme);
        context.style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(10.0, 4.0);
            style.spacing.interact_size.y = 24.0;
        });
        shared.set_window(Some(context.clone()));
        Window {
            shared,
            commands,
            outcome,
            picture,
            frames: 0,
            logo: logo(context),
            theme,
            tab: picture.map_or(0, |picture| picture.tab),
            settings,
            rig_types,
            ports: omnirig::serial::port_names(),
        }
    }

    /// `Main.pas, TMainForm.OkBtnClick`: the rigs take the settings, and the
    /// settings are saved.
    fn apply(&self) {
        let mut ini = config::load(&self.shared.ini_path);
        {
            let mut omni_rig = omni::lock(&self.shared.omni_rig);
            omni_rig.sett1 = self.settings[0].clone();
            omni_rig.sett2 = self.settings[1].clone();
            omni_rig.apply_settings();
            omni_rig.save_settings(&mut ini);
        }
        self.save(&ini);
    }

    fn save(&self, ini: &omnirig::Profile) {
        let path = &self.shared.ini_path;
        let saved = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| ini.save(path));
        if let Err(error) = saved {
            self.shared.log(&format!("{{!}}Settings not saved to {}: {error}", path.display()));
        }
    }

    /// The theme goes round: as the system has it, light, dark.
    fn next_theme(&mut self, context: &egui::Context) {
        let (theme, name) = match self.theme {
            ThemePreference::System => (ThemePreference::Light, "Light"),
            ThemePreference::Light => (ThemePreference::Dark, "Dark"),
            ThemePreference::Dark => (ThemePreference::System, "System"),
        };
        self.theme = theme;
        context.set_theme(theme);
        let mut ini = config::load(&self.shared.ini_path);
        ini.write_string("General", "Theme", name);
        self.save(&ini);
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.image((self.logo.id(), egui::vec2(40.0, 40.0)));
            ui.label(RichText::new("Omni-Rig").size(22.0).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (sign, name) = match self.theme {
                    ThemePreference::System => ("💻", "as the system"),
                    ThemePreference::Light => ("☀", "light"),
                    ThemePreference::Dark => ("🌙", "dark"),
                };
                if ui.button(sign).on_hover_text(format!("Theme: {name}")).clicked() {
                    self.next_theme(ui.ctx());
                }
                ui.label(RichText::new(CALLSIGN).size(16.0).strong().monospace());
            });
        });
        ui.add_space(2.0);
    }

    /// `Panel2`: the settings of a rig.
    fn rig_page(&mut self, ui: &mut egui::Ui, index: usize) {
        let settings = &mut self.settings[index];
        egui::Grid::new("fields").num_columns(2).spacing([14.0, 7.0]).min_col_width(92.0).show(ui, |ui| {
            ui.label("Rig type");
            ComboBox::from_id_salt("rig type")
                .selected_text(settings.rig_type.as_str())
                .width(FIELD_WIDTH)
                .height(300.0)
                .show_ui(ui, |ui| {
                    for name in &self.rig_types {
                        ui.selectable_value(&mut settings.rig_type, name.clone(), name);
                    }
                });
            ui.end_row();

            ui.label("Port");
            let shown = if settings.port.is_empty() { "(none)" } else { settings.port.as_str() };
            let ports = ComboBox::from_id_salt("port").selected_text(shown).width(FIELD_WIDTH).show_ui(ui, |ui| {
                ui.selectable_value(&mut settings.port, String::new(), "(none)");
                // a port that is not there now stays in the list while it is the chosen one
                let chosen = Some(settings.port.clone()).filter(|port| !port.is_empty() && !self.ports.contains(port));
                for name in chosen.iter().chain(&self.ports) {
                    ui.selectable_value(&mut settings.port, name.clone(), name);
                }
            });
            if ports.response.clicked() {
                self.ports = omnirig::serial::port_names();
            }
            ui.end_row();

            let baud_rates = BAUD_RATES.map(|rate| rate.to_string());
            let baud_rates: Vec<&str> = baud_rates.iter().map(String::as_str).collect();
            choice(ui, "Baud rate", &mut settings.baud_rate, &baud_rates);
            choice(ui, "Data bits", &mut settings.data_bits, &DATA_BITS);
            choice(ui, "Parity", &mut settings.parity, &PARITIES);
            choice(ui, "Stop bits", &mut settings.stop_bits, &STOP_BITS);
            choice(ui, "RTS", &mut settings.rts_mode, &RTS_MODES);
            choice(ui, "DTR", &mut settings.dtr_mode, &DTR_MODES);

            ui.label("Poll int., ms");
            ui.add_sized([FIELD_WIDTH, 24.0], DragValue::new(&mut settings.poll_ms).range(POLL_MS_RANGE).speed(10));
            ui.end_row();

            ui.label("Timeout, ms");
            ui.add_sized(
                [FIELD_WIDTH, 24.0],
                DragValue::new(&mut settings.timeout_ms).range(TIMEOUT_MS_RANGE).speed(10),
            );
            ui.end_row();
        });

        // not in OmniRig: how the rig is, with the settings that it has now
        let (status, frequency, problem) = {
            let mut omni_rig = omni::lock(&self.shared.omni_rig);
            let rig = omni_rig.rig(index + 1);
            let (status, name, problem) = (rig.status(), rig.port_config.name.clone(), rig.port_error());
            let frequency = [rig.freq(), rig.freq_a(), rig.freq_b()].into_iter().find(|frequency| *frequency != 0);
            // and why the port is not available: the other rig may have it
            let other = omni_rig.rig(2 - index);
            let problem = match status {
                RigStatus::PortBusy
                    if other.port_config.name == name
                        && matches!(other.status(), RigStatus::OnLine | RigStatus::NotResponding) =>
                {
                    Some(format!("{name} is used by RIG {}", 2 - index))
                }
                RigStatus::PortBusy => problem,
                _ => None,
            };
            (status, frequency, problem)
        };
        let color = match status {
            RigStatus::OnLine => Color32::from_rgb(46, 160, 67),
            RigStatus::NotResponding => Color32::from_rgb(210, 153, 34),
            RigStatus::PortBusy => Color32::from_rgb(218, 54, 51),
            RigStatus::NotConfigured | RigStatus::Disabled => Color32::GRAY,
        };
        ui.add_space(4.0);
        ui.separator();
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
            ui.painter().circle_filled(dot.center(), 5.0, color);
            ui.label(status.as_str());
            if let (RigStatus::OnLine, Some(frequency)) = (status, frequency) {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.monospace(hertz(frequency)));
            }
        });
        if let Some(problem) = problem {
            ui.label(RichText::new(problem).weak());
        }
    }

    /// `Panel3`: about the program.
    fn about_page(&self, ui: &mut egui::Ui) {
        let dark = ui.visuals().dark_mode;
        let blue = if dark { Color32::from_rgb(110, 168, 255) } else { Color32::from_rgb(0, 60, 220) };
        let green = if dark { Color32::from_rgb(63, 185, 80) } else { Color32::from_rgb(0, 128, 0) };
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            ui.add_space(6.0);
            ui.image((self.logo.id(), egui::vec2(64.0, 64.0)));
            ui.label(RichText::new("Omni-Rig").size(28.0).strong().italics().color(blue));
            ui.label(format!("Version {}.{}", OMNIRIG_VERSION.0, OMNIRIG_VERSION.1));
            ui.add_space(8.0);
            ui.label(RichText::new("FREEWARE").strong().italics().color(green));
            ui.add_space(8.0);
            ui.label("Copyright © 2003-2021");
            ui.label("Alex Shovkoplyas, VE3NEA");
            ui.hyperlink_to("ve3nea@dxatlas.com", "mailto:ve3nea@dxatlas.com?subject=OmniRig");
            ui.hyperlink_to("www.dxatlas.com/omnirig", "http://www.dxatlas.com/OmniRig");
            ui.add_space(8.0);
            ui.separator();
            ui.label(format!("Rust port {} by {CALLSIGN}", env!("CARGO_PKG_VERSION")));
            ui.hyperlink_to("cyberdev.space", "https://cyberdev.space");
        });
    }

    /// Saves the picture that the command line asked for, then closes.
    fn take_picture(&mut self, context: &egui::Context, picture: &Picture) {
        self.frames += 1;
        if self.frames == 5 {
            context.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::default()));
        }
        let taken = context.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = taken {
            let [width, height] = image.size.map(|side| side as u32);
            let saved =
                image::save_buffer(&picture.file, image.as_raw(), width, height, image::ExtendedColorType::Rgba8);
            if let Err(error) = saved {
                eprintln!("{}: {error}", picture.file.display());
            }
            *self.outcome = Outcome::Exit;
            context.send_viewport_cmd(ViewportCommand::Close);
        }
        context.request_repaint();
    }
}

impl eframe::App for Window<'_> {
    fn update(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(command) = self.commands.try_recv() {
            match command {
                // `Main.pas, TMainForm.ForceForeground`
                Command::Show => {
                    context.send_viewport_cmd(ViewportCommand::Minimized(false));
                    context.send_viewport_cmd(ViewportCommand::Focus);
                }
                Command::Hide => context.send_viewport_cmd(ViewportCommand::Close),
                Command::Exit => {
                    *self.outcome = Outcome::Exit;
                    context.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }

        egui::TopBottomPanel::top("header").show(context, |ui| self.header(ui));
        egui::TopBottomPanel::bottom("buttons").show(context, |ui| {
            ui.add_space(6.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // `Main.pas, TMainForm.CancelBtnClick` and `OkBtnClick`
                if ui.add_sized([80.0, 26.0], egui::Button::new("Cancel")).clicked() {
                    context.send_viewport_cmd(ViewportCommand::Close);
                }
                if ui.add_sized([80.0, 26.0], egui::Button::new("OK")).clicked() {
                    self.apply();
                    context.send_viewport_cmd(ViewportCommand::Close);
                }
            });
            ui.add_space(4.0);
        });
        egui::CentralPanel::default().show(context, |ui| {
            ui.horizontal(|ui| {
                for (index, name) in ["RIG 1", "RIG 2", "About"].into_iter().enumerate() {
                    ui.selectable_value(&mut self.tab, index, name);
                }
            });
            ui.separator();
            if self.tab == ABOUT { self.about_page(ui) } else { self.rig_page(ui, self.tab) }
        });

        if let Some(picture) = self.picture {
            self.take_picture(context, picture);
        }
    }
}

/// A field with a list to choose from, as the combo boxes of `Panel2`.
fn choice(ui: &mut egui::Ui, label: &str, index: &mut usize, items: &[&str]) {
    ui.label(label);
    ComboBox::from_id_salt(label).selected_text(items.get(*index).copied().unwrap_or("")).width(FIELD_WIDTH).show_ui(
        ui,
        |ui| {
            for (item_index, item) in items.iter().enumerate() {
                ui.selectable_value(index, item_index, *item);
            }
        },
    );
    ui.end_row();
}

/// A frequency as `14 074 000 Hz`.
fn hertz(frequency: i32) -> String {
    let digits = frequency.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(' ');
        }
        text.push(digit);
    }
    text + " Hz"
}

/// The logo as a texture, scaled for the largest size it is drawn at.
fn logo(context: &egui::Context) -> TextureHandle {
    let side = (64.0 * context.pixels_per_point()).round().clamp(64.0, 256.0) as u32;
    let image = match image::load_from_memory_with_format(LOGO, image::ImageFormat::Png) {
        Ok(image) => image.resize_exact(side, side, image::imageops::FilterType::Lanczos3).to_rgba8(),
        Err(_) => image::RgbaImage::new(1, 1),
    };
    let size = [image.width() as usize, image.height() as usize];
    context.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied(size, &image), egui::TextureOptions::LINEAR)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frequency_is_written_in_groups_of_three() {
        assert_eq!(hertz(14_074_000), "14 074 000 Hz");
        assert_eq!(hertz(432_100_000), "432 100 000 Hz");
        assert_eq!(hertz(137_500), "137 500 Hz");
        assert_eq!(hertz(999), "999 Hz");
    }
}
