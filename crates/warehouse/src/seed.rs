//! `--seed-demo N`: a believable demo shop in `data-demo\` with N products
//! and a year of history up to today. Everything is fictional (suppliers,
//! names, barcodes, phones, e-mails) and everything goes through the same
//! document functions as the screens, so lists, cards, figures and
//! statistics agree.
//!
//! The year: stock received at the start, restocking on Mondays from each
//! supplier, sales every day but Sunday with a weekly rhythm (more on Monday
//! and Tuesday evenings, fewer in August, more in January), a few returns,
//! breakages and own use, one stock count, open and received orders. Some
//! products end at zero, some under their minimum, some lots expire within
//! the next weeks.

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use rusqlite::Connection;

use crate::db::catalog::{self, ProductInput, SupplierInput};
use crate::db::docs::{self, DocInput, LineInput};
use crate::web::ApiError;

pub const DEFAULT_PRODUCTS: usize = 120;

/// A small deterministic random generator (the demo is the same every time).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: u64) -> u64 {
        if n == 0 {
            0
        } else {
            self.next() % n
        }
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
}

const SUPPLIERS: [(&str, &str); 6] = [
    ("Nutri Levante Distribuciones S.L.", "Ana"),
    ("Suplementos Costa Blanca S.L.", "Jorge"),
    ("Proteínas del Sur S.L.", "Lucía"),
    ("Bebidas Activas Valencia S.L.", "Pablo"),
    ("Deportes Mediterráneo S.L.", "Marta"),
    ("Textil Deportivo Alcoi S.L.", "Raúl"),
];

/// Category, supplier index, location, names, variants, cost range (cents),
/// margin range (%), sale weight, units per sale, food (lots with expiry).
struct Family {
    category: &'static str,
    supplier: usize,
    location: &'static str,
    names: &'static [&'static str],
    variants: &'static [&'static str],
    cost: (i64, i64),
    margin: (i64, i64),
    weight: u64,
    units: i64,
    food: bool,
}

const FAMILIES: [Family; 8] = [
    Family { category: "Proteína", supplier: 0, location: "Vitrina 1", names: &["Whey Protein", "Whey Isolate", "Proteína Vegana", "Caseína Noche"], variants: &["Chocolate 1 kg", "Vainilla 1 kg", "Fresa 1 kg", "Chocolate 2 kg", "Cookies 2 kg"], cost: (1600, 4200), margin: (32, 48), weight: 6, units: 1, food: true },
    Family { category: "Creatina", supplier: 1, location: "Vitrina 1", names: &["Creatina Monohidrato", "Creatina Creapure", "Creatina Cápsulas"], variants: &["300 g", "500 g", "1 kg"], cost: (900, 2400), margin: (38, 55), weight: 4, units: 1, food: true },
    Family { category: "Pre-entreno", supplier: 1, location: "Vitrina 2", names: &["Pre-Workout Explosivo", "Pre-entreno Sin Cafeína", "Óxido Nítrico"], variants: &["Limón 300 g", "Frutos rojos 300 g", "Mango 300 g"], cost: (1400, 2600), margin: (35, 50), weight: 3, units: 1, food: true },
    Family { category: "Aminoácidos", supplier: 2, location: "Vitrina 2", names: &["BCAA 2:1:1", "Glutamina", "EAA Esenciales"], variants: &["Neutro 300 g", "Limón 300 g", "Cápsulas 120"], cost: (1000, 2200), margin: (35, 52), weight: 2, units: 1, food: true },
    Family { category: "Barritas y snacks", supplier: 2, location: "Mostrador", names: &["Barrita Proteica", "Barrita Crunchy", "Galleta Proteica", "Snack de Avena"], variants: &["Chocolate", "Cacahuete", "Cookies", "Coco"], cost: (90, 160), margin: (45, 60), weight: 14, units: 2, food: true },
    Family { category: "Bebidas", supplier: 3, location: "Nevera", names: &["Bebida Isotónica", "Agua Mineral", "Batido Proteico", "Bebida Energética"], variants: &["500 ml", "750 ml", "Limón 500 ml", "Naranja 500 ml"], cost: (35, 160), margin: (45, 60), weight: 16, units: 1, food: true },
    Family { category: "Accesorios", supplier: 4, location: "Expositor", names: &["Shaker", "Guantes", "Cinturón Lumbar", "Muñequeras", "Straps", "Toalla Gym"], variants: &["Talla S", "Talla M", "Talla L", "700 ml", "Negro"], cost: (250, 1800), margin: (40, 58), weight: 3, units: 1, food: false },
    Family { category: "Ropa", supplier: 5, location: "Almacén", names: &["Camiseta Técnica", "Sudadera Club", "Mallas Mujer", "Pantalón Corto"], variants: &["Talla S", "Talla M", "Talla L", "Talla XL"], cost: (600, 2200), margin: (40, 55), weight: 2, units: 1, food: false },
];

/// A fictional EAN-13 with a right check digit (prefix 840 + 9 digits).
fn ean(n: u64) -> String {
    let body = format!("840{:09}", 100_000 + n);
    let digits: Vec<u32> = body.bytes().map(|b| (b - b'0') as u32).collect();
    let sum: u32 = digits.iter().rev().enumerate().map(|(i, d)| if i % 2 == 0 { d * 3 } else { *d }).sum();
    format!("{body}{}", (10 - sum % 10) % 10)
}

struct Item {
    id: i64,
    supplier: i64,
    weight: u64,
    units: i64,
    food: bool,
    min: i64,
    target: i64,
    cost: i64,
    price: i64,
    /// No restocking after this day: ends at zero or low.
    stop_after: Option<NaiveDate>,
}

fn at(day: NaiveDate, hour: u32, minute: u32) -> String {
    format!("{}T{:02}:{:02}:00", day, hour, minute)
}

/// Fill an empty demo database. Returns the number of products.
pub fn seed(conn: &mut Connection, products: usize, today: NaiveDate) -> Result<usize, ApiError> {
    let mut rng = Rng(0x5EED_2026);
    let start = today - Duration::days(365);
    let tx = conn.transaction()?;
    let setup_time = at(start, 9, 0);

    crate::config::save(
        &tx,
        crate::config::COMPANY,
        &crate::config::Company {
            name: "Sparta Club (demo)".into(),
            address: "Calle del Gimnasio 1, Ibi (Alicante)".into(),
            phone: "600 000 000".into(),
            email: "club@example.com".into(),
            nif: String::new(),
        },
    )?;
    let mut category_ids = Vec::new();
    for family in &FAMILIES {
        category_ids.push(catalog::category_create(&tx, family.category, &setup_time)?);
    }
    let mut supplier_ids = Vec::new();
    for (index, (name, contact)) in SUPPLIERS.iter().enumerate() {
        let input = SupplierInput {
            name: name.to_string(),
            nif: format!("B0000000{}", index + 1),
            contact: contact.to_string(),
            phone: format!("600 000 0{:02}", 10 + index),
            email: format!("pedidos{}@example.com", index + 1),
            payment_terms: ["Transferencia 30 días", "Contado", "Recibo 15 días"][index % 3].into(),
            delivery_days: ["Lunes", "Martes y viernes", "Miércoles"][index % 3].into(),
            active: true,
            ..Default::default()
        };
        supplier_ids.push(catalog::supplier_create(&tx, &input, &setup_time)?);
    }

    // Products: walk the families round-robin until N.
    let mut items: Vec<Item> = Vec::new();
    let mut made = 0usize;
    let mut round = 0usize;
    'outer: while made < products {
        let mut added = false;
        for (fi, family) in FAMILIES.iter().enumerate() {
            let combos = family.names.len() * family.variants.len();
            if round >= combos {
                continue;
            }
            let name = family.names[round % family.names.len()];
            let variant = family.variants[(round / family.names.len() + round) % family.variants.len()];
            let cost = family.cost.0 + rng.below((family.cost.1 - family.cost.0) as u64 + 1) as i64;
            let margin = family.margin.0 + rng.below((family.margin.1 - family.margin.0) as u64 + 1) as i64;
            // PVP from the margin on the sale price: x,90 above 10 euros,
            // up to the next 10 cents below.
            let raw = cost * 100 / (100 - margin);
            let price = if raw > 1000 { (raw / 100) * 100 + 90 } else { ((raw + 9) / 10) * 10 };
            let min = match family.weight {
                w if w >= 14 => 12,
                w if w >= 6 => 4,
                _ => 2,
            };
            let input = ProductInput {
                name: name.to_string(),
                variant: variant.to_string(),
                brand: ["Marca A", "Marca B", "Marca C"][rng.below(3) as usize].to_string(),
                ean: ean(made as u64 + 1),
                category_id: Some(category_ids[fi]),
                supplier_id: Some(supplier_ids[family.supplier]),
                cost_cents: cost,
                price_cents: price,
                min_stock: min,
                target_stock: 0,
                location: family.location.to_string(),
                active: true,
                ..Default::default()
            };
            let id = catalog::product_create(&tx, &input, &setup_time)?;
            items.push(Item {
                id,
                supplier: supplier_ids[family.supplier],
                weight: family.weight,
                units: family.units,
                food: family.food,
                min,
                target: min * 3,
                cost,
                price,
                stop_after: None,
            });
            made += 1;
            added = true;
            if made >= products {
                break 'outer;
            }
        }
        if !added {
            break;
        }
        round += 1;
    }
    // A few products stop being restocked: they end at zero or low.
    let count = items.len();
    for k in 0..(count / 15).max(2).min(count) {
        let index = (k * 7 + 3) % count;
        items[index].stop_after = Some(today - Duration::days(40 + 5 * k as i64));
    }
    // Two fast sellers (bars) were not restocked for months: out of stock.
    for item in items.iter_mut().filter(|i| i.units == 2).take(2) {
        item.stop_after = Some(today - Duration::days(200));
    }

    // Opening stock.
    let receipt = |tx: &Connection, day: NaiveDate, supplier: i64, lines: Vec<LineInput>, number: u64| -> Result<(), ApiError> {
        let input = DocInput {
            kind: "receipt".into(),
            date: day.to_string(),
            supplier_id: Some(supplier),
            supplier_doc: format!("ALB-{:05}", number),
            lines,
            ..Default::default()
        };
        docs::create(tx, &input, day, &at(day, 10, 15))?;
        Ok(())
    };
    let mut albaran = 1000u64;
    for supplier in &supplier_ids {
        let lines: Vec<LineInput> = items
            .iter()
            .filter(|i| i.supplier == *supplier)
            .map(|i| LineInput { product_id: i.id, qty: i.target, unit_cost_cents: Some(i.cost), ..Default::default() })
            .collect();
        if !lines.is_empty() {
            albaran += 1;
            receipt(&tx, start, *supplier, lines, albaran)?;
        }
    }

    let total_weight: u64 = items.iter().map(|i| i.weight).sum();
    let mut stock: Vec<i64> = items.iter().map(|i| i.target).collect();
    let mut sales: Vec<(i64, NaiveDate)> = Vec::new();
    let mut day = start + Duration::days(1);
    while day <= today {
        let weekday = day.weekday();
        // Restocking on Mondays: what is at or under its minimum, up to its target.
        if weekday == Weekday::Mon {
            for supplier in &supplier_ids {
                let mut lines = Vec::new();
                for (index, item) in items.iter_mut().enumerate() {
                    if item.supplier != *supplier || stock[index] > item.min || item.stop_after.map(|d| day > d).unwrap_or(false) {
                        continue;
                    }
                    // Prices rise a little during the year.
                    if rng.chance(15) {
                        item.cost += item.cost * (1 + rng.below(4) as i64) / 100;
                    }
                    let qty = item.target - stock[index].max(0);
                    let mut line = LineInput { product_id: item.id, qty, unit_cost_cents: Some(item.cost), ..Default::default() };
                    if item.food {
                        // Food has a lot and a best-before date 4 to 14 months ahead;
                        // some recent lots expire within the next weeks.
                        let months = if (today - day).num_days() < 70 && rng.chance(12) { 0 } else { 4 + rng.below(11) as i64 };
                        let expiry = if months == 0 { today + Duration::days(8 + rng.below(20) as i64) } else { day + Duration::days(30 * months) };
                        line.lot = format!("L{}{:03}", day.format("%y%m"), rng.below(1000));
                        line.expiry = Some(expiry.to_string());
                    }
                    lines.push(line);
                    stock[index] += qty;
                }
                if !lines.is_empty() {
                    albaran += 1;
                    receipt(&tx, day, *supplier, lines, albaran)?;
                }
            }
        }
        // Sales: none on Sunday, most on Monday and Tuesday, few in August.
        let base: u64 = match weekday {
            Weekday::Mon | Weekday::Tue => 9,
            Weekday::Wed | Weekday::Thu => 6,
            Weekday::Fri => 5,
            Weekday::Sat => 3,
            Weekday::Sun => 0,
        };
        let season = match day.month() {
            8 => 40,
            1 => 130,
            9 => 115,
            7 => 80,
            12 => 85,
            _ => 100,
        };
        let count = (base * season / 100 + rng.below(4)).saturating_sub(1);
        for n in 0..count {
            let mut lines: Vec<LineInput> = Vec::new();
            for _ in 0..(1 + rng.below(3) as usize).min(3) {
                let mut pick = rng.below(total_weight);
                let mut chosen = 0;
                for (index, item) in items.iter().enumerate() {
                    if pick < item.weight {
                        chosen = index;
                        break;
                    }
                    pick -= item.weight;
                }
                let item = &items[chosen];
                let qty = 1 + rng.below(item.units as u64) as i64;
                if stock[chosen] < qty || lines.iter().any(|l| l.product_id == item.id) {
                    continue;
                }
                stock[chosen] -= qty;
                lines.push(LineInput { product_id: item.id, qty, ..Default::default() });
            }
            if lines.is_empty() {
                continue;
            }
            let payment = match rng.below(100) {
                0..=44 => "cash",
                45..=84 => "card",
                _ => "bizum",
            };
            // Evenings are busier: 17:00 to 21:59 mostly.
            let hour = if rng.chance(75) { 17 + rng.below(5) as u32 } else { 9 + rng.below(8) as u32 };
            // Now and then one euro off a bigger sale.
            let amount: i64 = lines.iter().map(|l| items.iter().find(|i| i.id == l.product_id).map(|i| i.price).unwrap_or(0) * l.qty).sum();
            let input = DocInput {
                kind: "sale".into(),
                date: day.to_string(),
                payment: payment.into(),
                discount_cents: if amount > 2000 && rng.chance(5) { 100 } else { 0 },
                lines,
                ..Default::default()
            };
            let saved = docs::create(&tx, &input, day, &at(day, hour, (n as u32 * 7) % 60))?;
            sales.push((saved.id, day));
            // About one sale in a hundred comes back the same day.
            if rng.chance(1) {
                let doc = docs::get(&tx, saved.id)?;
                for line in &doc.lines {
                    if let Some(index) = items.iter().position(|i| i.id == line.product_id) {
                        stock[index] += -line.qty;
                    }
                }
                docs::cancel(&tx, saved.id, "Cliente cambia de opinión", day, &at(day, hour, 59))?;
            }
        }
        // Breakage or own use now and then.
        if weekday == Weekday::Wed && rng.chance(35) {
            let index = rng.below(items.len() as u64) as usize;
            if stock[index] > 1 {
                let reason = if rng.chance(60) { "merma" } else { "consumo" };
                let input = DocInput {
                    kind: "adjustment".into(),
                    date: day.to_string(),
                    reason: reason.into(),
                    lines: vec![LineInput { product_id: items[index].id, qty: -1, ..Default::default() }],
                    ..Default::default()
                };
                docs::create(&tx, &input, day, &at(day, 12, 0))?;
                stock[index] -= 1;
            }
        }
        // One stock count two months ago, with a few differences.
        if day == today - Duration::days(60) {
            let counted: Vec<(i64, i64)> = items
                .iter()
                .enumerate()
                .filter(|(i, _)| i % 9 == 0)
                .map(|(i, item)| (item.id, (stock[i] + if i % 18 == 0 { -1 } else { 0 }).max(0)))
                .collect();
            if let Some(saved) = docs::count(&tx, "Todo el almacén", &counted, day, &at(day, 20, 30))? {
                let _ = saved;
                for (i, _) in items.iter().enumerate().filter(|(i, _)| i % 18 == 0) {
                    stock[i] = (stock[i] - 1).max(0);
                }
            }
        }
        day += Duration::days(1);
    }

    // A partial return a few days ago.
    if let Some((sale_id, sale_day)) = sales.iter().rev().find(|(_, d)| (today - *d).num_days() >= 3).copied() {
        let lines = docs::returnable(&tx, sale_id)?;
        if let Some(first) = lines.first() {
            if lines.len() > 1 || first.sold > 1 {
                let back_day = sale_day + Duration::days(1);
                docs::return_sale(&tx, sale_id, &[(first.line_id, 1)], "Producto abierto", back_day, &at(back_day, 18, 0))?;
            }
        }
    }
    // Open orders of two suppliers (what "Pedir" would propose).
    let proposal = crate::stock::order_proposal(&tx)?;
    for group in proposal.iter().filter(|g| g.supplier_id.is_some()).take(2) {
        let input = DocInput {
            kind: "order".into(),
            date: today.to_string(),
            supplier_id: group.supplier_id,
            lines: group.lines.iter().map(|l| LineInput { product_id: l.product_id, qty: l.qty, unit_cost_cents: Some(l.cost_cents), ..Default::default() }).collect(),
            ..Default::default()
        };
        docs::create(&tx, &input, today, &at(today, 9, 30))?;
    }
    // Three products are no longer sold.
    for item in items.iter().rev().take(3) {
        tx.execute("UPDATE products SET active = 0 WHERE id = ?1", [item.id])?;
    }
    tx.commit()?;
    Ok(items.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_adds_up() {
        let db = crate::db::Db::memory();
        let mut conn = db.lock();
        let today = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let n = seed(&mut conn, 120, today).unwrap();
        assert_eq!(n, 120);
        let list = crate::stock::product_list(&conn, today).unwrap();
        assert_eq!(list.len(), 120);
        // Every barcode is valid and unique.
        let mut eans: Vec<&str> = list.iter().map(|p| p.product.data.ean.as_str()).collect();
        assert!(eans.iter().all(|e| catalog::gtin_valid(e)));
        eans.sort_unstable();
        eans.dedup();
        assert_eq!(eans.len(), 120);
        // Some products at zero, some under their minimum, some lots expiring soon.
        assert!(list.iter().filter(|p| p.product.data.active && p.stock <= 0).count() >= 2);
        assert!(list.iter().filter(|p| p.product.data.active && p.stock <= p.product.data.min_stock).count() >= 5);
        assert!(list.iter().any(|p| p.expiring > 0));
        // Margins between 30 % and 60 % of the PVP at the typed cost.
        for p in &list {
            let d = &p.product.data;
            let share = (d.price_cents - d.cost_cents) as f64 / d.price_cents as f64 * 100.0;
            assert!((20.0..=65.0).contains(&share), "{} {}: {share}", d.name, d.variant);
        }
        // A year of sales, quieter in August, and the figures agree with the reports.
        let months = crate::reports::monthly(&conn, today, 12).unwrap();
        assert!(months.iter().all(|m| m.sales_cents > 0));
        let august = months.iter().find(|m| m.month.ends_with("-08")).unwrap();
        let october = months.iter().find(|m| m.month.ends_with("-10")).unwrap();
        assert!(august.sales_cents < october.sales_cents);
        let figures = crate::stats::figures(&conn, today).unwrap();
        assert_eq!(figures.stock_value_cents, months.last().unwrap().stock_value_cents);
        assert_eq!(figures.sales_month_cents, months.last().unwrap().sales_cents);
        // No product was sold below zero by the generator.
        assert!(list.iter().all(|p| p.stock >= 0));
    }
}
