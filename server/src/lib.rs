//! The Deacons Publishers back-office server: one API for the office, the
//! delivery agents' portal and the affiliates' dashboard, with roles and
//! permissions checked on every request.

pub mod app;
pub mod audit;
pub mod auth;
pub mod config;
pub mod db;
pub mod edge;
pub mod error;
pub mod modules;
pub mod perms;
pub mod rules;
pub mod state;
pub mod storage;
pub mod util;
