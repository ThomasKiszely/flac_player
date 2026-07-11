#![windows_subsystem = "windows"]


use iced::{
    executor, time, Application, Command, Element, Length, Settings, Subscription, Theme, Size,
    widget::{Column, Text, Button, Row, Scrollable, Slider, container, Rule, horizontal_space, scrollable},
};
use iced::event::{self, Event};
use iced::keyboard::{self, Key, key::Named};
use iced::window::icon;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use std::fs::File;
use std::io::BufReader;
use rodio::{OutputStream, OutputStreamHandle, Sink, Decoder, Source};
use claxon::FlacReader;

pub fn main() -> iced::Result {
    let icon_data = include_bytes!("../images/icon1.png");

    // Dynamisk indlæsning af ikonstørrelse
    let icon = image::load_from_memory(icon_data)
        .ok()
        .and_then(|img| {
            let rgba = img.to_rgba8();
            let (width, height) = rgba.dimensions();
            icon::from_rgba(rgba.into_raw(), width, height).ok()
        });

    Player::run(Settings {
        window: iced::window::Settings {
            size: Size::new(800.0, 650.0),
            icon, // Nu bruger den de korrekte dimensioner fra billedet
            ..Default::default()
        },
        ..Default::default()
    })
}

struct Player {
    files: Vec<PathBuf>,
    _stream: OutputStream,
    handle: OutputStreamHandle,
    sink: Arc<Sink>,
    volume: f32,
    is_paused: bool,
    current_song_duration: Option<Duration>,
    elapsed_time: Duration,
    current_index: Option<usize>,
}

#[derive(Debug, Clone)]
enum Message {
    ChooseFolder,
    FolderChosen(Option<PathBuf>),
    Play(usize),
    Stop,
    PauseResume,
    NextSong,
    PreviousSong,
    VolumeChanged(f32),
    Seek(f32),
    Tick,
    Event(Event),
}

impl Application for Player {
    type Executor = executor::Default;
    type Message = Message;
    type Theme = Theme;
    type Flags = ();

    fn new(_flags: ()) -> (Self, Command<Message>) {
        let (stream, handle) = OutputStream::try_default().expect("Lydfejl");
        let sink = Sink::try_new(&handle).expect("Sink-fejl");

        (
            Self {
                files: vec![],
                _stream: stream,
                handle,
                sink: Arc::new(sink),
                volume: 0.5,
                is_paused: false,
                current_song_duration: None,
                elapsed_time: Duration::ZERO,
                current_index: None,
            },
            Command::none(),
        )
    }

    fn title(&self) -> String { String::from("Thomas' Flac Player") }
    fn theme(&self) -> Theme { Theme::Dark }

    fn subscription(&self) -> Subscription<Message> {
        let tick = if self.current_index.is_some() && !self.is_paused {
            time::every(Duration::from_millis(500)).map(|_| Message::Tick)
        } else {
            Subscription::none()
        };

        let keyboard = event::listen().map(Message::Event);

        Subscription::batch(vec![tick, keyboard])
    }





    fn update(&mut self, message: Message) -> Command<Message> {
        match message {
            Message::ChooseFolder => {
                return Command::perform(
                    async { rfd::AsyncFileDialog::new().pick_folder().await.map(|f| f.path().to_path_buf()) },
                    Message::FolderChosen,
                );
            }
            Message::FolderChosen(Some(path)) => { self.files = read_flac_files(&path); }
            Message::FolderChosen(None) => {}
            Message::Play(index) => {
                if self.current_index == Some(index) {
                    return self.update(Message::PauseResume);
                }
                if let Some(path) = self.files.get(index) {
                    let file_name = path.file_name().unwrap().to_string_lossy();
                    if file_name.to_lowercase().contains("brazilian funk") {
                        use native_dialog::{MessageDialog, MessageType};
                        let confirmed = MessageDialog::new()
                            .set_type(MessageType::Info)
                            .set_title("JEBUS!?!")
                            .set_text("This is Brazilian Funk. Sure you want to do this???")
                            .show_confirm()
                            .unwrap();

                        if !confirmed {
                            let is_at_end = self.current_song_duration
                                .map(|d| self.elapsed_time >= d)
                                .unwrap_or(false);

                            if self.current_index.is_some() && self.current_index != Some(index) {
                                if is_at_end {
                                    self.is_paused = true;
                                    self.sink.pause();
                                    self.elapsed_time = Duration::ZERO;
                                }
                                return Command::none();
                            } else {
                                let next = index + 1;
                                if next < self.files.len() {
                                    return self.update(Message::Play(next));
                                }
                                return self.update(Message::Stop);
                            }
                        }
                    }
                    self.sink.stop();

                    let duration = match FlacReader::open(path) {
                        Ok(reader) => {
                            let info = reader.streaminfo();
                            let secs = info.samples.unwrap_or(0) as f32 / info.sample_rate as f32;
                            Some(Duration::from_secs_f32(secs))
                        }
                        Err(_) => None,
                    };

                    if let Ok(new_sink) = Sink::try_new(&self.handle) {
                        new_sink.set_volume(self.volume);
                        self.sink = Arc::new(new_sink);
                        self.is_paused = false;
                        self.elapsed_time = Duration::ZERO;
                        self.current_index = Some(index);
                        self.current_song_duration = duration;

                        let file = File::open(path).expect("Filfejl");
                        let source = Decoder::new(BufReader::new(file)).unwrap();
                        self.sink.append(source);
                    }
                }
            }
            Message::Stop => {
                self.sink.stop();
                self.current_index = None;
                self.elapsed_time = Duration::ZERO;
                self.current_song_duration = None;
                self.is_paused = false;
            }
            Message::PauseResume => {
                if self.is_paused { self.sink.play(); } else { self.sink.pause(); }
                self.is_paused = !self.is_paused;
            }
            Message::NextSong => {
                if let Some(idx) = self.current_index {
                    let next = idx + 1;
                    if next < self.files.len() { return self.update(Message::Play(next)); }
                }
            }
            Message::PreviousSong => {
                if let Some(idx) = self.current_index {
                    if self.elapsed_time.as_secs() > 3 {
                        self.current_index = None;
                        return self.update(Message::Play(idx));
                    } else if idx > 0 {
                        return self.update(Message::Play(idx - 1));
                    }
                }
            }
            Message::VolumeChanged(v) => {
                self.volume = v;
                self.sink.set_volume(v);
            }
            Message::Seek(percent) => {
                if let (Some(idx), Some(duration)) = (self.current_index, self.current_song_duration) {
                    let seek_time = Duration::from_secs_f32(duration.as_secs_f32() * (percent / 100.0));
                    self.elapsed_time = seek_time;

                    if let Some(path) = self.files.get(idx) {
                        self.sink.stop();
                        if let Ok(new_sink) = Sink::try_new(&self.handle) {
                            new_sink.set_volume(self.volume);
                            self.sink = Arc::new(new_sink);
                            let file = File::open(path).unwrap();
                            let source = Decoder::new(BufReader::new(file)).unwrap().skip_duration(seek_time);
                            self.sink.append(source);
                            if self.is_paused { self.sink.pause(); }
                        }
                    }
                }
            }
            Message::Tick => {
                if !self.is_paused && self.current_index.is_some() {
                    self.elapsed_time += Duration::from_millis(500);
                    if let Some(total) = self.current_song_duration {
                        if self.elapsed_time >= total {
                            return self.update(Message::NextSong);
                        }
                    }
                }
            }
            Message::Event(Event::Keyboard(key_event)) => {
                if let keyboard::Event::KeyPressed { key, .. } = key_event {
                    match key {
                        Key::Named(Named::Space) => {
                            return self.update(Message::PauseResume);
                        }
                        _ => {}
                    }
                }
            }
            Message::Event(_) => {}
        }
        Command::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let current_secs = self.elapsed_time.as_secs();
        let total_duration_secs = self.current_song_duration.map(|d| d.as_secs()).unwrap_or(0);
        let progress = if total_duration_secs > 0 {
            (self.elapsed_time.as_secs_f32() / total_duration_secs as f32) * 100.0
        } else { 0.0 };

        let controls = Row::new()
            .spacing(10)
            .push(Button::new("VÆLG MAPPE").on_press(Message::ChooseFolder).style(iced::theme::Button::Custom(Box::new(RockButtonStyle))))
            .push(horizontal_space().width(20))
            .push(Button::new(" « ").on_press(Message::PreviousSong).style(iced::theme::Button::Custom(Box::new(RockButtonStyle))))
            .push(Button::new(if self.is_paused { "SPIL" } else { "PAUSE" }).on_press(Message::PauseResume).style(iced::theme::Button::Custom(Box::new(RockButtonStyle))))
            .push(Button::new(" » ").on_press(Message::NextSong).style(iced::theme::Button::Custom(Box::new(RockButtonStyle))))
            .push(Button::new("STOP").on_press(Message::Stop).style(iced::theme::Button::Custom(Box::new(RockButtonStyle))));

        let volume_controls = Row::new()
            .spacing(10)
            .align_items(iced::Alignment::Center)
            .push(Text::new(format!("VOL: {:.0}%", self.volume * 100.0)).size(12))
            .push(Slider::new(0.0..=1.0, self.volume, Message::VolumeChanged)
                .step(0.01)
                .width(100)
                .style(iced::theme::Slider::Custom(Box::new(RockSliderStyle))));

        let top_bar = Row::new()
            .push(controls)
            .push(horizontal_space().width(Length::Fill))
            .push(volume_controls);

        let progress_bar = Column::new()
            .spacing(5)
            .push(Slider::new(0.0..=100.0, progress, Message::Seek).style(iced::theme::Slider::Custom(Box::new(RockSliderStyle))))
            .push(Row::new()
                .push(Text::new(format_time(current_secs)).size(14))
                .push(horizontal_space().width(Length::Fill))
                .push(Text::new(format_time(total_duration_secs)).size(14))
            );

        let mut song_list = Column::new().spacing(5);
        for (i, path) in self.files.iter().enumerate() {
            let is_playing = self.current_index == Some(i);
            let filename = path.file_name().unwrap().to_string_lossy();
            // Inde i dit song_list loop:
            let status_text = if is_playing {
                if self.is_paused { "PAUSED" } else { "PLAYING" }
            }  else { "" };


            song_list = song_list.push(
                Button::new(
                    Row::new()
                        .align_items(iced::Alignment::Center)
                        .padding([0, 10])
                        .push(Text::new(format!("{:02}.", i + 1))
                            .size(12)
                            .style(iced::theme::Text::Color(iced::Color::from_rgb8(80, 80, 80))))
                        .push(horizontal_space().width(15))
                        .push(Text::new(filename)
                            .style(if is_playing {
                                iced::theme::Text::Color(iced::Color::from_rgb8(255, 255, 0))
                            } else {
                                iced::theme::Text::Default
                            }))
                        .push(horizontal_space().width(Length::Fill))
                        .push(Text::new(status_text)
                            .size(10)
                            .style(iced::theme::Text::Color(iced::Color::from_rgb8(255, 255, 0))))
                )
                    .on_press(Message::Play(i))
                    .width(Length::Fill)
                    .padding(12)
                    .style(iced::theme::Button::Custom(Box::new(RockButtonStyle)))
            );
        }

        container(
            Column::new()
                .spacing(20)
                .push(top_bar)
                .push(progress_bar)
                .push(Rule::horizontal(1))
                .push(Scrollable::new(song_list).style(iced::theme::Scrollable::Custom(Box::new(RockScrollableStyle))))
        )
            .padding(25)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(iced::theme::Container::Custom(Box::new(MainBackgroundStyle)))
            .into()
    }
}

fn format_time(secs: u64) -> String { format!("{:02}:{:02}", secs / 60, secs % 60) }
fn read_flac_files(folder: &PathBuf) -> Vec<PathBuf> {
    let mut files = vec![];
    if let Ok(entries) = std::fs::read_dir(folder) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "flac") { files.push(path); }
        }
    }
    files.sort();
    files
}

struct RockButtonStyle;
impl iced::widget::button::StyleSheet for RockButtonStyle {
    type Style = Theme;
    fn active(&self, _: &Theme) -> iced::widget::button::Appearance {
        iced::widget::button::Appearance {
            background: Some(iced::Background::Color(iced::Color::from_rgb8(30, 30, 30))),
            border: iced::Border { radius: 8.0.into(), width: 1.0, color: iced::Color::from_rgb8(100, 100, 0) },
            text_color: iced::Color::WHITE,
            ..Default::default()
        }
    }
    fn hovered(&self, t: &Theme) -> iced::widget::button::Appearance {
        let mut a = self.active(t);
        a.background = Some(iced::Background::Color(iced::Color::from_rgb8(50, 50, 0)));
        a.border.color = iced::Color::from_rgb8(255, 255, 0);
        a
    }
}

struct RockSliderStyle;
impl iced::widget::slider::StyleSheet for RockSliderStyle {
    type Style = Theme;
    fn active(&self, _: &Theme) -> iced::widget::slider::Appearance {
        iced::widget::slider::Appearance {
            rail: iced::widget::slider::Rail { colors: (iced::Color::from_rgb8(255, 255, 0), iced::Color::from_rgb8(40, 40, 40)), width: 4.0, border_radius: 2.0.into() },
            handle: iced::widget::slider::Handle { shape: iced::widget::slider::HandleShape::Circle { radius: 7.0 }, color: iced::Color::from_rgb8(255, 255, 0), border_width: 1.0, border_color: iced::Color::BLACK },
        }
    }
    fn hovered(&self, t: &Theme) -> iced::widget::slider::Appearance { self.active(t) }
    fn dragging(&self, t: &Theme) -> iced::widget::slider::Appearance { self.active(t) }
}

struct MainBackgroundStyle;
impl container::StyleSheet for MainBackgroundStyle {
    type Style = Theme;
    fn appearance(&self, _: &Theme) -> container::Appearance {
        container::Appearance { background: Some(iced::Background::Color(iced::Color::from_rgb8(15, 15, 15))), text_color: Some(iced::Color::WHITE), ..Default::default() }
    }
}

struct RockScrollableStyle;
impl scrollable::StyleSheet for RockScrollableStyle {
    type Style = Theme;
    fn active(&self, _: &Theme) -> scrollable::Appearance {
        scrollable::Appearance {
            scrollbar: scrollable::Scrollbar {
                background: Some(iced::Background::Color(iced::Color::from_rgb8(20, 20, 20))),
                border: iced::Border { radius: 5.0.into(), width: 0.0, color: iced::Color::TRANSPARENT },
                scroller: scrollable::Scroller { color: iced::Color::from_rgb8(255, 255, 0), border: iced::Border { radius: 5.0.into(), width: 0.0, color: iced::Color::TRANSPARENT } },
            },
            container: container::Appearance::default(), gap: None,
        }
    }
    fn hovered(&self, t: &Theme, _: bool) -> scrollable::Appearance { self.active(t) }
}