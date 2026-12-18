//! `--seed-demo`: a small believable gym shop in the demo folder. Fictional
//! suppliers and products; a few sales and own uses today, so the screens
//! show something. Everything goes through the same functions as the screens.

use std::path::Path;

use chrono::NaiveDate;
use rusqlite::Connection;
use rust_embed::RustEmbed;

use crate::db::shop::{self, ProductInput};
use crate::web::ApiError;

/// Photos of the demo products (made with ChatGPT for the demo, no real
/// brands): `demo/NN.jpg` belongs to the NN-th product of the list below.
#[derive(RustEmbed)]
#[folder = "demo/"]
struct DemoPhotos;

/// (name, price in cents, supplier, stock)
const PRODUCTS: &[(&str, i64, &str, i64)] = &[
    ("Agua mineral 500 ml", 150, "Bebidas Activas Valencia", 48),
    ("Agua mineral 1,5 l", 250, "Bebidas Activas Valencia", 18),
    ("Bebida isotónica limón", 220, "Bebidas Activas Valencia", 24),
    ("Bebida isotónica naranja", 220, "Bebidas Activas Valencia", 20),
    ("Bebida energética", 250, "Bebidas Activas Valencia", 16),
    ("Batido proteico chocolate", 350, "Nutri Levante", 12),
    ("Batido proteico vainilla", 350, "Nutri Levante", 9),
    ("Barrita proteica cacahuete", 260, "Nutri Levante", 30),
    ("Barrita proteica chocolate", 260, "Nutri Levante", 2),
    ("Barrita proteica cookies", 280, "Nutri Levante", 22),
    ("Barrita crunchy coco", 210, "Nutri Levante", 14),
    ("Whey protein chocolate 1 kg", 3490, "Proteínas del Sur", 6),
    ("Whey protein vainilla 1 kg", 3490, "Proteínas del Sur", 4),
    ("Whey isolate fresa 1 kg", 4290, "Proteínas del Sur", 3),
    ("Creatina monohidrato 300 g", 1990, "Proteínas del Sur", 8),
    ("Creatina monohidrato 500 g", 2790, "Proteínas del Sur", 0),
    ("Pre-entreno frutos rojos", 2490, "Proteínas del Sur", 5),
    ("BCAA cápsulas", 1890, "Proteínas del Sur", 7),
    ("Shaker Sparta Club", 990, "Deportes Mediterráneo", 15),
    ("Guantes de entreno talla M", 1490, "Deportes Mediterráneo", 6),
    ("Guantes de entreno talla L", 1490, "Deportes Mediterráneo", 4),
    ("Toalla de microfibra", 1290, "Deportes Mediterráneo", 10),
    ("Candado de taquilla", 690, "Deportes Mediterráneo", 12),
    ("Camiseta técnica talla M", 1990, "Deportes Mediterráneo", 8),
    ("Camiseta técnica talla L", 1990, "Deportes Mediterráneo", 6),
    ("Cinta para muñecas", 590, "Deportes Mediterráneo", 9),
    ("Bolitas proteicas cacao", 320, "Nutri Levante", 10),
    ("Comba de saltar", 990, "Deportes Mediterráneo", 5),
];

/// Make the demo catalogue; returns the number of products.
pub fn seed(conn: &mut Connection, today: NaiveDate, photos_dir: &Path) -> Result<usize, ApiError> {
    let tx = conn.transaction()?;
    let at = |hour: u32, minute: u32| format!("{}T{:02}:{:02}:00", today, hour, minute);
    let mut ids = Vec::new();
    for (name, price, supplier, stock) in PRODUCTS {
        let input = ProductInput { name: (*name).into(), price_cents: *price, supplier: (*supplier).into(), stock: Some(*stock) };
        let id = shop::create(&tx, &input, today, &at(8, 0))?;
        if let Some(photo) = DemoPhotos::get(&format!("{:02}.jpg", ids.len() + 1)) {
            if crate::media::save_photo(photos_dir, id, &photo.data).is_ok() {
                shop::photo_changed(&tx, id, true, &at(8, 0))?;
            }
        }
        ids.push(id);
    }
    // A few days at the counter: sales (some to a named customer) and what
    // the family took. (product index, kind, units, for whom, days ago, time)
    let moves: [(usize, &str, i64, &str, i64, u32, u32); 18] = [
        (0, "sale", 2, "", 3, 10, 5),
        (11, "sale", 1, "Laura", 3, 18, 40),
        (2, "own_use", 1, "Álex", 3, 19, 10),
        (7, "sale", 2, "", 2, 9, 30),
        (5, "sale", 1, "", 2, 12, 15),
        (0, "own_use", 2, "Dani", 2, 17, 0),
        (18, "sale", 1, "Marcos", 2, 19, 45),
        (9, "sale", 1, "", 1, 10, 20),
        (4, "own_use", 1, "Álex", 1, 11, 0),
        (14, "sale", 1, "Laura", 1, 18, 30),
        (0, "sale", 2, "", 0, 9, 12),
        (7, "sale", 1, "", 0, 9, 40),
        (5, "sale", 1, "", 0, 10, 5),
        (0, "own_use", 1, "Dani", 0, 10, 30),
        (11, "sale", 1, "Marcos", 0, 11, 15),
        (9, "sale", 2, "", 0, 11, 50),
        (2, "own_use", 1, "Álex", 0, 12, 20),
        (18, "sale", 1, "", 0, 12, 45),
    ];
    // One demo seller (password 1234) sells; own use is signed by the administrator.
    crate::db::sellers::add(&tx, "Marta", "1234", &at(8, 0))?;
    for (index, kind, units, person, days_ago, hour, minute) in moves {
        let day = today - chrono::Duration::days(days_ago);
        let seller = if kind == "sale" { "Marta" } else { crate::db::sellers::ADMIN_NAME };
        shop::take(&tx, ids[index], kind, units, person, seller, day, &format!("{}T{:02}:{:02}:00", day, hour, minute))?;
    }
    tx.commit()?;
    Ok(ids.len())
}
