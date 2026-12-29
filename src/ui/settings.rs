use eframe::egui::{self, Sense, Vec2};

use crate::app::App;
use crate::config::{Quality, ThemeChoice};
use crate::ffmpeg;
use crate::platform;
use crate::theme;
use crate::widgets::{self, ButtonKind};

const FPS_CHOICES: [u32; 4] = [15, 24, 30, 60];
const SCALE_CHOICES: [u32; 3] = [100, 75, 50];
const COUNTDOWN_CHOICES: [u32; 3] = [0, 3, 5];

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let p = app.pal;
    let ctx = ui.ctx().clone();
    let mut dirty = false;

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.label(
            egui::RichText::new("Settings")
                .font(theme::semibold(20.0))
                .color(p.text),
        );
        ui.label(
            egui::RichText::new("How clips are captured, encoded, and where they land")
                .size(12.0)
                .color(p.text_secondary),
        );
    });
    ui.add_space(12.0);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // ---- Output -------------------------------------------------
            widgets::section_title(ui, &p, "OUTPUT");
            widgets::card(&p).show(ui, |ui| {
                let dir = app.settings.output_dir.display().to_string();
                widgets::row(ui, &p, "Save recordings to", Some(&dir), |ui| {
                    if widgets::button(ui, &p, "Choose…", ButtonKind::Secondary).clicked() {
                        if let Some(folder) = rfd::FileDialog::new()
                            .set_directory(&app.settings.output_dir)
                            .pick_folder()
                        {
                            app.settings.output_dir = folder;
                            let dir = app.settings.output_dir.clone();
                            app.library.refresh(&dir);
                            dirty = true;
                        }
                    }
                    if widgets::icon_button(ui, &p, 26.0, widgets::icon_folder, "Open folder").clicked()
                    {
                        crate::capture::naming::ensure_dir(&app.settings.output_dir);
                        platform::open_path(&app.settings.output_dir);
                    }
                });
                widgets::separator(ui, &p);
                widgets::row(
                    ui,
                    &p,
                    "Reveal in Explorer after saving",
                    Some("Jump to the new file as soon as a recording stops"),
                    |ui| {
                        if widgets::toggle(ui, &mut app.settings.reveal_after_save, p.accent).changed()
                        {
                            dirty = true;
                        }
                    },
                );
            });

            ui.add_space(14.0);

            // ---- Video --------------------------------------------------
            widgets::section_title(ui, &p, "VIDEO");
            widgets::card(&p).show(ui, |ui| {
                widgets::row(ui, &p, "Frame rate", Some("Higher is smoother and heavier"), |ui| {
                    let mut index = FPS_CHOICES
                        .iter()
                        .position(|f| *f == app.settings.fps)
                        .unwrap_or(2);
                    let labels = ["15", "24", "30", "60"];
                    if widgets::segmented(ui, &p, "fps", &labels, &mut index) {
                        app.settings.fps = FPS_CHOICES[index];
                        dirty = true;
                    }
                });
                widgets::separator(ui, &p);

                widgets::row(ui, &p, "Quality", Some(app.settings.quality.hint()), |ui| {
                    let mut index = Quality::ALL
                        .iter()
                        .position(|q| *q == app.settings.quality)
                        .unwrap_or(1);
                    let labels: Vec<&str> = Quality::ALL.iter().map(|q| q.label()).collect();
                    if widgets::segmented(ui, &p, "quality", &labels, &mut index) {
                        app.settings.quality = Quality::ALL[index];
                        dirty = true;
                    }
                });
                widgets::separator(ui, &p);

                widgets::row(
                    ui,
                    &p,
                    "Resolution",
                    Some("Scale the exported video down to shrink the file"),
                    |ui| {
                        let mut index = SCALE_CHOICES
                            .iter()
                            .position(|s| *s == app.settings.scale_percent)
                            .unwrap_or(0);
                        let labels = ["100%", "75%", "50%"];
                        if widgets::segmented(ui, &p, "scale", &labels, &mut index) {
                            app.settings.scale_percent = SCALE_CHOICES[index];
                            dirty = true;
                        }
                    },
                );
                widgets::separator(ui, &p);

                let info = ffmpeg::info();
                let resolved = info.resolve_encoder(&app.settings.encoder);
                widgets::row(
                    ui,
                    &p,
                    "Encoder",
                    Some(&format!("Currently using {}", ffmpeg::encoder_label(resolved))),
                    |ui| {
                        let selected = if app.settings.encoder == "auto" {
                            "Automatic".to_string()
                        } else {
                            ffmpeg::encoder_label(&app.settings.encoder)
                        };
                        egui::ComboBox::from_id_salt("encoder")
                            .selected_text(selected)
                            .width(190.0)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(app.settings.encoder == "auto", "Automatic")
                                    .clicked()
                                {
                                    app.settings.encoder = "auto".to_string();
                                    dirty = true;
                                }
                                for encoder in &info.encoders {
                                    let label = ffmpeg::encoder_label(encoder);
                                    if ui
                                        .selectable_label(app.settings.encoder == *encoder, label)
                                        .clicked()
                                    {
                                        app.settings.encoder = (*encoder).to_string();
                                        dirty = true;
                                    }
                                }
                            });
                    },
                );
            });

            ui.add_space(14.0);

            // ---- Audio --------------------------------------------------
            widgets::section_title(ui, &p, "AUDIO");
            widgets::card(&p).show(ui, |ui| {
                widgets::row(
                    ui,
                    &p,
                    "Record audio",
                    Some("Mixes a DirectShow input (microphone or Stereo Mix) into the file"),
                    |ui| {
                        if widgets::toggle(ui, &mut app.settings.audio_enabled, p.accent).changed() {
                            dirty = true;
                            if app.settings.audio_enabled && app.audio_devices.is_empty() {
                                app.load_audio_devices();
                            }
                        }
                        let (icon, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                        let tint = if app.settings.audio_enabled {
                            p.accent
                        } else {
                            p.text_tertiary
                        };
                        widgets::icon_mic(ui.painter(), icon, tint);
                    },
                );

                if app.settings.audio_enabled {
                    widgets::separator(ui, &p);
                    let hint = if app.audio_loading {
                        "Looking for inputs…".to_string()
                    } else if app.audio_devices.is_empty() {
                        "No DirectShow audio inputs found".to_string()
                    } else {
                        format!("{} input(s) available", app.audio_devices.len())
                    };
                    widgets::row(ui, &p, "Input", Some(&hint), |ui| {
                        if widgets::icon_button(ui, &p, 26.0, widgets::icon_refresh, "Rescan inputs")
                            .clicked()
                        {
                            app.load_audio_devices();
                        }
                        let selected = if app.settings.audio_device.is_empty() {
                            "None".to_string()
                        } else {
                            app.settings.audio_device.clone()
                        };
                        egui::ComboBox::from_id_salt("audio-device")
                            .selected_text(shorten(&selected, 28))
                            .width(230.0)
                            .show_ui(ui, |ui| {
                                let devices = app.audio_devices.clone();
                                for device in devices {
                                    if ui
                                        .selectable_label(
                                            app.settings.audio_device == device,
                                            &device,
                                        )
                                        .clicked()
                                    {
                                        app.settings.audio_device = device;
                                        dirty = true;
                                    }
                                }
                            });
                    });
                }
            });

            ui.add_space(14.0);

            // ---- Recording ----------------------------------------------
            widgets::section_title(ui, &p, "RECORDING");
            widgets::card(&p).show(ui, |ui| {
                widgets::row(
                    ui,
                    &p,
                    "Countdown",
                    Some("Pause before the first frame so you can get ready"),
                    |ui| {
                        let mut index = COUNTDOWN_CHOICES
                            .iter()
                            .position(|c| *c == app.settings.countdown_secs)
                            .unwrap_or(1);
                        let labels = ["Off", "3s", "5s"];
                        if widgets::segmented(ui, &p, "countdown", &labels, &mut index) {
                            app.settings.countdown_secs = COUNTDOWN_CHOICES[index];
                            dirty = true;
                        }
                    },
                );
                widgets::separator(ui, &p);
                widgets::row(
                    ui,
                    &p,
                    "Hide this app from the recording",
                    Some("Keeps the controls on screen but out of the video"),
                    |ui| {
                        if widgets::toggle(ui, &mut app.settings.exclude_app_from_capture, p.accent)
                            .changed()
                        {
                            app.apply_capture_exclusion();
                            dirty = true;
                        }
                    },
                );
            });

            ui.add_space(14.0);

            // ---- Appearance ---------------------------------------------
            widgets::section_title(ui, &p, "APPEARANCE");
            widgets::card(&p).show(ui, |ui| {
                widgets::row(ui, &p, "Theme", Some("Match the system or pin one"), |ui| {
                    let choices = [ThemeChoice::Auto, ThemeChoice::Light, ThemeChoice::Dark];
                    let mut index = choices
                        .iter()
                        .position(|t| *t == app.settings.theme)
                        .unwrap_or(0);
                    let labels = ["Auto", "Light", "Dark"];
                    if widgets::segmented(ui, &p, "theme", &labels, &mut index) {
                        app.settings.theme = choices[index];
                        app.refresh_theme(&ctx);
                        dirty = true;
                    }
                });
            });

            ui.add_space(14.0);

            // ---- About --------------------------------------------------
            widgets::section_title(ui, &p, "ABOUT");
            widgets::card(&p).show(ui, |ui| {
                let info = ffmpeg::info();
                let version = if info.available {
                    format!("ffmpeg {}", info.version)
                } else {
                    "ffmpeg not found on PATH".to_string()
                };
                widgets::row(ui, &p, "Encoding backend", Some(&version), |ui| {
                    widgets::chip(
                        ui,
                        &p,
                        if info.available { "Ready" } else { "Missing" },
                        if info.available { p.success } else { p.danger },
                        false,
                    );
                });
                widgets::separator(ui, &p);
                widgets::row(
                    ui,
                    &p,
                    "Capture",
                    Some("Desktop Duplication via xcap, piped to ffmpeg as H.264/MP4"),
                    |ui| {
                        ui.label(
                            egui::RichText::new("r_capturescreen 0.1.0")
                                .size(11.5)
                                .color(p.text_tertiary),
                        );
                    },
                );
            });

            ui.add_space(8.0);
        });

    if dirty {
        app.persist();
    }
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    format!("{kept}…")
}
