//! Altrum: a terminal-inspired desktop web browser.
//!
//! The crate is split so the browser's state machine can be tested without a
//! display server. Only [`app`] and [`browser`] touch Tao, Wry or GTK.

pub mod app;
pub mod artwork;
pub mod blocking;
pub mod bookmarks;
pub mod browser;
pub mod commands;
pub mod config;
pub mod consent;
pub mod downloads;
pub mod engine;
pub mod find;
pub mod history;
pub mod internal;
pub mod navigation;
pub mod privacy;
pub mod storage;
pub mod store;
pub mod tabs;
pub mod ui;
