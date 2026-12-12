pub mod desktop;
pub mod epic;
pub mod game_pass;
pub mod launch;
pub mod library;
pub mod metadata;
pub mod steam;
pub mod workspace;
pub mod xbox;
#[cfg(any(feature = "desktop", test))]
mod xbox_account;

#[cfg(feature = "desktop")]
mod store_cache;
