//! Minimal SVG path parser for the icons of the old HTML (24 x 24 viewBox): absolute segments
//! the window code turns into Direct2D geometry.

/// One segment in absolute coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    /// Elliptical arc to `(x, y)`: radii, x-axis rotation in degrees, large-arc and sweep flags.
    Arc {
        rx: f32,
        ry: f32,
        rot: f32,
        large: bool,
        sweep: bool,
        x: f32,
        y: f32,
    },
    Close,
}

struct Tokens<'a> {
    s: &'a [u8],
    i: usize,
}

impl Tokens<'_> {
    fn skip(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b',' | b'\n' | b'\t' | b'\r')
        {
            self.i += 1;
        }
    }

    fn command(&mut self) -> Option<u8> {
        self.skip();
        let c = *self.s.get(self.i)?;
        if c.is_ascii_alphabetic() {
            self.i += 1;
            Some(c)
        } else {
            None
        }
    }

    fn at_number(&mut self) -> bool {
        self.skip();
        self.s
            .get(self.i)
            .is_some_and(|c| c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.'))
    }

    fn number(&mut self) -> Option<f32> {
        self.skip();
        let start = self.i;
        if matches!(self.s.get(self.i), Some(b'-' | b'+')) {
            self.i += 1;
        }
        let mut dot = false;
        while let Some(&c) = self.s.get(self.i) {
            if c.is_ascii_digit() {
                self.i += 1;
            } else if c == b'.' && !dot {
                dot = true;
                self.i += 1;
            } else {
                break;
            }
        }
        if matches!(self.s.get(self.i), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.s.get(self.i), Some(b'-' | b'+')) {
                self.i += 1;
            }
            while self.s.get(self.i).is_some_and(u8::is_ascii_digit) {
                self.i += 1;
            }
        }
        std::str::from_utf8(&self.s[start..self.i])
            .ok()?
            .parse()
            .ok()
    }

    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let c = *self.s.get(self.i)?;
        self.i += 1;
        match c {
            b'0' => Some(false),
            b'1' => Some(true),
            _ => None,
        }
    }
}

/// Parses `d` into absolute segments; `None` on malformed input.
pub fn parse(d: &str) -> Option<Vec<Seg>> {
    let mut t = Tokens {
        s: d.as_bytes(),
        i: 0,
    };
    let mut out = Vec::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    let mut cmd = t.command()?;
    loop {
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        match cmd.to_ascii_uppercase() {
            b'M' => {
                x = ox + t.number()?;
                y = oy + t.number()?;
                sx = x;
                sy = y;
                out.push(Seg::Move(x, y));
                // Extra pairs after a moveto are linetos.
                cmd = if rel { b'l' } else { b'L' };
                if !t.at_number() {
                    match t.command() {
                        Some(c) => cmd = c,
                        None => break,
                    }
                }
                continue;
            }
            b'L' => {
                x = ox + t.number()?;
                y = oy + t.number()?;
                out.push(Seg::Line(x, y));
            }
            b'H' => {
                x = ox + t.number()?;
                out.push(Seg::Line(x, y));
            }
            b'V' => {
                y = oy + t.number()?;
                out.push(Seg::Line(x, y));
            }
            b'C' => {
                let x1 = ox + t.number()?;
                let y1 = oy + t.number()?;
                let x2 = ox + t.number()?;
                let y2 = oy + t.number()?;
                x = ox + t.number()?;
                y = oy + t.number()?;
                out.push(Seg::Cubic(x1, y1, x2, y2, x, y));
            }
            b'A' => {
                let rx = t.number()?;
                let ry = t.number()?;
                let rot = t.number()?;
                let large = t.flag()?;
                let sweep = t.flag()?;
                x = ox + t.number()?;
                y = oy + t.number()?;
                out.push(Seg::Arc {
                    rx,
                    ry,
                    rot,
                    large,
                    sweep,
                    x,
                    y,
                });
            }
            b'Z' => {
                x = sx;
                y = sy;
                out.push(Seg::Close);
                match t.command() {
                    Some(c) => {
                        cmd = c;
                        continue;
                    }
                    None => break,
                }
            }
            _ => return None,
        }
        if !t.at_number() {
            match t.command() {
                Some(c) => cmd = c,
                None => break,
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_and_absolute_commands() {
        let segs = parse("M7 5h3.5v14H7zm6.5 0H17v14h-3.5z").unwrap();
        assert_eq!(segs[0], Seg::Move(7.0, 5.0));
        assert_eq!(segs[1], Seg::Line(10.5, 5.0));
        assert_eq!(segs[2], Seg::Line(10.5, 19.0));
        assert_eq!(segs[3], Seg::Line(7.0, 19.0));
        assert_eq!(segs[4], Seg::Close);
        assert_eq!(segs[5], Seg::Move(13.5, 5.0));
        assert_eq!(segs.len(), 10);
    }

    #[test]
    fn packed_numbers_and_curves() {
        let segs = parse("M6 19c0 1.1.9 2 2 2h8").unwrap();
        assert_eq!(segs[1], Seg::Cubic(6.0, 20.1, 6.9, 21.0, 8.0, 21.0));
        assert_eq!(segs[2], Seg::Line(16.0, 21.0));
    }

    #[test]
    fn arcs_and_implicit_lines() {
        let segs = parse("M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06").unwrap();
        let Seg::Arc { x, y, sweep, .. } = segs[1] else {
            panic!("arc expected");
        };
        assert!((x - 19.73).abs() < 1e-4 && (y - 16.82).abs() < 1e-4 && !sweep);
        let segs = parse("M8 5v14l11-7z").unwrap();
        assert_eq!(segs[2], Seg::Line(19.0, 12.0));
    }

    #[test]
    fn every_icon_of_the_old_ui_parses() {
        for d in crate::icons::ALL {
            assert!(parse(d).is_some(), "{d}");
        }
    }
}
