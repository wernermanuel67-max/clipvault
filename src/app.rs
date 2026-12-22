use crate::clipboard::{start_watcher, write_clipboard_text};
use crate::store::{ClipStore, FilterTab, format_relative_time};
use eframe::egui;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct ClipVaultApp {
    store: Arc<Mutex<ClipStore>>,
    last_written: Arc<Mutex<Option<String>>>,
    watcher_stop: Arc<AtomicBool>,
    search_query: String,
    active_tab: FilterTab,
    show_snippet_form: bool,
    new_snippet_title: String,
    new_snippet_content: String,
    status: Option<(String, Instant)>,
}

impl ClipVaultApp {
    pub fn new(cc: &eframe::CreationContext<'_>, store: ClipStore) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());

        let store = Arc::new(Mutex::new(store));
        let last_written = Arc::new(Mutex::new(None));
        let watcher_stop = Arc::new(AtomicBool::new(false));

        let _handle = start_watcher(
            Arc::clone(&store),
            Arc::clone(&last_written),
            Arc::clone(&watcher_stop),
        );

        Self {
            store,
            last_written,
            watcher_stop,
            search_query: String::new(),
            active_tab: FilterTab::All,
            show_snippet_form: false,
            new_snippet_title: String::new(),
            new_snippet_content: String::new(),
            status: None,
        }
    }

    fn set_status(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), Instant::now()));
    }

    fn copy_entry(&mut self, text: &str) {
        if let Ok(mut lw) = self.last_written.lock() {
            *lw = Some(text.to_string());
        }
        match write_clipboard_text(text) {
            Ok(()) => self.set_status("Copied to clipboard"),
            Err(err) => self.set_status(format!("Copy failed: {err}")),
        }
    }
}

impl Drop for ClipVaultApp {
    fn drop(&mut self) {
        self.watcher_stop.store(true, Ordering::Relaxed);
    }
}

fn preview_text(text: &str) -> String {
    let lines: Vec<&str> = text.lines().take(4).collect();
    let joined = lines.join("\n");
    let char_count = joined.chars().count();
    if char_count > 260 {
        let truncated: String = joined.chars().take(260).collect();
        format!("{truncated}...")
    } else if text.lines().count() > 4 {
        format!("{joined}\n...")
    } else {
        joined
    }
}

impl eframe::App for ClipVaultApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Refresh periodically so background clipboard captures appear immediately
        ctx.request_repaint_after(Duration::from_millis(500));

        // Expire transient status toast after 3.5 seconds
        if let Some((_, ts)) = &self.status
            && ts.elapsed() > Duration::from_millis(3500)
        {
            self.status = None;
        }

        let (all_count, pinned_count, snippet_count, storage_path) = {
            let guard = self.store.lock().expect("store lock poisoned");
            (
                guard.count_by_tab(FilterTab::All),
                guard.count_by_tab(FilterTab::Pinned),
                guard.count_by_tab(FilterTab::Snippets),
                guard.path().display().to_string(),
            )
        };

        // Top header + search + tabs
        egui::TopBottomPanel::top("top_panel")
            .frame(
                egui::Frame::new()
                    .fill(ctx.style().visuals.panel_fill)
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("ClipVault");
                    ui.label(
                        egui::RichText::new(format!("({all_count} items)"))
                            .small()
                            .weak(),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button("Clear Unpinned")
                            .on_hover_text("Remove all unpinned clipboard entries (keeps pinned & snippets)")
                            .clicked()
                        {
                            let removed = {
                                let mut guard = self.store.lock().expect("store lock poisoned");
                                let n = guard.clear_unpinned();
                                let _ = guard.save();
                                n
                            };
                            self.set_status(format!("Cleared {removed} unpinned item(s)"));
                        }

                        let btn_label = if self.show_snippet_form {
                            "Close Snippet Form"
                        } else {
                            "+ New Snippet"
                        };
                        if ui.button(btn_label).clicked() {
                            self.show_snippet_form = !self.show_snippet_form;
                        }
                    });
                });

                ui.add_space(8.0);

                // Search bar
                ui.horizontal(|ui| {
                    ui.label("Search:");
                    let search_edit = egui::TextEdit::singleline(&mut self.search_query)
                        .hint_text("Type to filter clipboard history & snippets...")
                        .desired_width(ui.available_width() - 36.0);
                    ui.add(search_edit);

                    if !self.search_query.is_empty() && ui.button("X").clicked() {
                        self.search_query.clear();
                    }
                });

                ui.add_space(8.0);

                // Filter tabs
                ui.horizontal(|ui| {
                    ui.selectable_value(
                        &mut self.active_tab,
                        FilterTab::All,
                        format!("All ({all_count})"),
                    );
                    ui.selectable_value(
                        &mut self.active_tab,
                        FilterTab::Pinned,
                        format!("Pinned ({pinned_count})"),
                    );
                    ui.selectable_value(
                        &mut self.active_tab,
                        FilterTab::Snippets,
                        format!("Snippets ({snippet_count})"),
                    );
                });
            });

        // Bottom status bar
        egui::TopBottomPanel::bottom("bottom_panel")
            .frame(
                egui::Frame::new()
                    .fill(ctx.style().visuals.extreme_bg_color)
                    .inner_margin(egui::Margin::symmetric(14, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some((msg, _)) = &self.status {
                        ui.label(
                            egui::RichText::new(msg)
                                .small()
                                .color(egui::Color32::from_rgb(120, 220, 140)),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("Watching clipboard...")
                                .small()
                                .weak(),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(storage_path).small().weak());
                    });
                });
            });

        // Main content panel
        egui::CentralPanel::default().show(ctx, |ui| {
            // Optional collapsible New Snippet form
            if self.show_snippet_form {
                egui::Frame::new()
                    .fill(egui::Color32::from_rgb(32, 36, 44))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(10))
                    .stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(70, 90, 120)))
                    .show(ui, |ui| {
                        ui.label(egui::RichText::new("Create Reusable Snippet").strong());
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_snippet_title)
                                .hint_text("Optional title (e.g. Work Email, SSH Command)")
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(4.0);
                        ui.add(
                            egui::TextEdit::multiline(&mut self.new_snippet_content)
                                .hint_text("Snippet content...")
                                .desired_rows(3)
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if ui.button("Save Snippet").clicked() {
                                let title = Some(self.new_snippet_title.clone());
                                let content = self.new_snippet_content.clone();
                                let added = {
                                    let mut guard = self.store.lock().expect("store lock poisoned");
                                    let ok = guard.add_snippet(title, content);
                                    if ok {
                                        let _ = guard.save();
                                    }
                                    ok
                                };
                                if added {
                                    self.new_snippet_title.clear();
                                    self.new_snippet_content.clear();
                                    self.show_snippet_form = false;
                                    self.active_tab = FilterTab::Snippets;
                                    self.set_status("Snippet saved");
                                } else {
                                    self.set_status("Snippet content cannot be empty");
                                }
                            }
                            if ui.button("Cancel").clicked() {
                                self.show_snippet_form = false;
                            }
                        });
                    });
                ui.add_space(10.0);
            }

            // Snapshot filtered entries to avoid holding the mutex during UI interaction
            let entries = {
                let guard = self.store.lock().expect("store lock poisoned");
                guard
                    .filtered_entries(self.active_tab, &self.search_query)
                    .into_iter()
                    .cloned()
                    .collect::<Vec<_>>()
            };

            if entries.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(48.0);
                    let empty_msg = if !self.search_query.trim().is_empty() {
                        "No entries match your search."
                    } else {
                        match self.active_tab {
                            FilterTab::All => "Clipboard history is empty. Copy any text to capture it automatically.",
                            FilterTab::Pinned => "No pinned items yet. Click Pin on any entry to keep it here.",
                            FilterTab::Snippets => "No snippets yet. Click '+ New Snippet' to add reusable text.",
                        }
                    };
                    ui.label(egui::RichText::new(empty_msg).weak());
                });
                return;
            }

            let mut copy_text: Option<String> = None;
            let mut toggle_pin_id: Option<u64> = None;
            let mut delete_id: Option<u64> = None;

            egui::ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    for entry in &entries {
                        let border_color = if entry.pinned {
                            egui::Color32::from_rgb(220, 175, 65)
                        } else if entry.is_snippet {
                            egui::Color32::from_rgb(90, 150, 230)
                        } else {
                            egui::Color32::from_rgb(55, 58, 66)
                        };

                        egui::Frame::new()
                            .fill(egui::Color32::from_rgb(30, 32, 38))
                            .corner_radius(egui::CornerRadius::same(8))
                            .inner_margin(egui::Margin::same(10))
                            .stroke(egui::Stroke::new(1.0_f32, border_color))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());

                                // Card header row
                                ui.horizontal(|ui| {
                                    if entry.is_snippet {
                                        let badge = entry
                                            .title
                                            .as_deref()
                                            .map(|t| format!("[SNIPPET] {t}"))
                                            .unwrap_or_else(|| "[SNIPPET]".to_string());
                                        ui.label(
                                            egui::RichText::new(badge)
                                                .small()
                                                .strong()
                                                .color(egui::Color32::from_rgb(130, 185, 255)),
                                        );
                                    }
                                    if entry.pinned {
                                        ui.label(
                                            egui::RichText::new("[PINNED]")
                                                .small()
                                                .strong()
                                                .color(egui::Color32::from_rgb(235, 195, 85)),
                                        );
                                    }

                                    ui.label(
                                        egui::RichText::new(format_relative_time(entry.timestamp_secs))
                                            .small()
                                            .weak(),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!("{} chars", entry.content.chars().count()))
                                            .small()
                                            .weak(),
                                    );

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("Delete").clicked() {
                                                delete_id = Some(entry.id);
                                            }
                                            let pin_text = if entry.pinned { "Unpin" } else { "Pin" };
                                            if ui.small_button(pin_text).clicked() {
                                                toggle_pin_id = Some(entry.id);
                                            }
                                            if ui.small_button("Copy").clicked() {
                                                copy_text = Some(entry.content.clone());
                                            }
                                        },
                                    );
                                });

                                ui.add_space(4.0);

                                // Content preview
                                ui.label(
                                    egui::RichText::new(preview_text(&entry.content)).monospace(),
                                );
                            });

                        ui.add_space(6.0);
                    }
                });

            if let Some(text) = copy_text {
                self.copy_entry(&text);
            }
            if let Some(id) = toggle_pin_id {
                let mut guard = self.store.lock().expect("store lock poisoned");
                if guard.toggle_pin(id) {
                    let _ = guard.save();
                }
            }
            if let Some(id) = delete_id {
                let deleted = {
                    let mut guard = self.store.lock().expect("store lock poisoned");
                    let ok = guard.delete(id);
                    if ok {
                        let _ = guard.save();
                    }
                    ok
                };
                if deleted {
                    self.set_status("Entry deleted");
                }
            }
        });
    }
}
