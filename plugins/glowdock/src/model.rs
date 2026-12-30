use super::*;
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub icon: Icon,
    pub pins: Vec<usize>,
    pub wins: Vec<HWND>,
    pub block: usize,
}
impl Item {
    pub fn tile(&self, h: HWND) -> Tile {
        Tile {
            icon: self.icon.clone(),
            count: self.wins.len(),
            active: self.wins.contains(&h),
            block: self.block,
        }
    }
    fn new(icon: Icon, block: usize) -> Self {
        Self {
            icon,
            pins: vec![],
            wins: vec![],
            block,
        }
    }
}
fn matches_path(p: &str, path: &str) -> bool {
    let p = p.to_lowercase();
    let path = path.to_lowercase();
    if p.contains('\\') {
        return p == path;
    }
    let name = path.rsplit('\\').next().unwrap_or("");
    p == name || p == "calc.exe" && matches!(name, "calculatorapp.exe" | "calculator.exe")
}
pub fn items(v: &Values, pins: &[Pin], win: &[(HWND, String)], clock: &str) -> Vec<Item> {
    let mut items = vec![];
    if v["start"] == true {
        items.push(Item::new(Icon::Start, 0))
    }
    if v["search"] == true {
        items.push(Item::new(Icon::Search, 0))
    }
    for (i, p) in pins.iter().enumerate() {
        let found = if p.group.is_empty() {
            None
        } else {
            items
                .iter_mut()
                .find(|item| item.pins.first().is_some_and(|&j| pins[j].group == p.group))
        };
        if let Some(item) = found {
            item.pins.push(i);
            if let Icon::Group(paths) = &mut item.icon {
                paths.push(p.path.clone());
            }
        } else {
            let mut t = Item::new(
                if p.group.is_empty() {
                    Icon::File(p.path.clone())
                } else {
                    Icon::Group(vec![p.path.clone()])
                },
                1,
            );
            t.pins.push(i);
            items.push(t);
        }
    }
    for (h, path) in win {
        if let Some(item) = items.iter_mut().find(|t| match &t.icon {
            Icon::File(p) => matches_path(p, path),
            Icon::Group(ps) => ps.iter().any(|p| matches_path(p, path)),
            _ => false,
        }) {
            item.wins.push(*h)
        } else if v["running"] == true {
            let mut t = Item::new(Icon::File(path.clone()), 2);
            t.wins.push(*h);
            items.push(t);
        }
    }
    if v["tray"] == true {
        items.push(Item::new(Icon::Tray, 3))
    }
    if v["volume"] == true {
        items.push(Item::new(Icon::Volume, 3))
    }
    if v["clock"] == true {
        items.push(Item::new(Icon::Clock(clock.into()), 3))
    }
    if v["system"] == true || items.is_empty() {
        items.push(Item::new(Icon::System, 3))
    }
    items
}
pub fn reorder(pins: &[Pin], src: &[usize], dst: &[usize]) -> Vec<Pin> {
    if src.is_empty() || dst.is_empty() || src == dst {
        return pins.to_vec();
    }
    let end = src[0] < dst[0];
    let target = if end {
        *dst.last().unwrap() + 1
    } else {
        dst[0]
    };
    let mut result = vec![];
    for i in 0..=pins.len() {
        if i == target {
            result.extend(src.iter().map(|&j| pins[j].clone()));
        }
        if i < pins.len() && !src.contains(&i) {
            result.push(pins[i].clone())
        }
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn groups() {
        let v = manifest().normalize(&Values::new());
        let mut p = pins(&v);
        p[0].group = "Work".into();
        p[2].group = "Work".into();
        let w = vec![
            (1 as HWND, r"C:\Windows\notepad.exe".into()),
            (2 as HWND, r"C:\Windows\notepad.exe".into()),
        ];
        let t = items(&v, &p, &w, "00:00");
        assert_eq!(t[2].pins, [0, 2]);
        assert_eq!(t[3].wins.len(), 2);
        assert_eq!(
            reorder(&p, &[0, 2], &[1]),
            [p[1].clone(), p[0].clone(), p[2].clone()]
        );
    }
}
