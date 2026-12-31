pub mod radiobrowser;
pub mod tunein;

use crate::types::Station;
use anyhow::Error;
use async_trait::async_trait;
use regex::Regex;

#[async_trait]
pub trait Provider {
    async fn search(&self, name: String) -> Result<Vec<Station>, Error>;
    async fn get_station(&self, id: String) -> Result<Option<Station>, Error>;
    async fn browse(
        &self,
        category: String,
        offset: u32,
        limit: u32,
    ) -> Result<Vec<Station>, Error>;
    async fn categories(&self, offset: u32, limit: u32) -> Result<Vec<String>, Error>;

    /// Tell the provider that the user started to play this station.
    ///
    /// Radio Browser is a community database without accounts. The only
    /// way it learns which stations people really listen to is this
    /// "click": the clicks are what its public popularity lists and the
    /// `clickcount` of every station are made of. A player that counts
    /// makes these numbers better for everybody who uses the database,
    /// the users of this program included. A provider without such a
    /// counter does nothing here.
    async fn count_click(&self, station_id: &str);
}

pub fn is_valid_uuid(uuid: &str) -> bool {
    let uuid_pattern = Regex::new(
        r"^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[1-5][0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}$"
    ).unwrap();

    uuid_pattern.is_match(uuid)
}
