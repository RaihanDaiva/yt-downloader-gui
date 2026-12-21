mod deps;
mod download;
mod metadata;
mod url;

use iced::widget::{center, text};
use iced::{Element, Task};

fn main() -> iced::Result {
    iced::application(App::default, App::update, App::view)
        .title("YouTube Downloader")
        .run()
}

#[derive(Default)]
struct App;

#[derive(Debug, Clone)]
enum Message {}

impl App {
    fn update(&mut self, message: Message) -> Task<Message> {
        match message {}
    }

    fn view(&self) -> Element<'_, Message> {
        center(text("YouTube Downloader")).into()
    }
}
