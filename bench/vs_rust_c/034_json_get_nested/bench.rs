struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(s: &'a str) -> Self {
        Self { bytes: s.as_bytes(), pos: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, ch: u8) -> bool {
        self.skip_ws();
        if self.peek() == Some(ch) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_str(&mut self) -> Option<&'a str> {
        if !self.expect(b'"') {
            return None;
        }
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b == b'\\' {
                self.pos += 2;
            } else if b == b'"' {
                let s = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                self.pos += 1;
                return Some(s);
            } else {
                self.pos += 1;
            }
        }
        None
    }

    fn skip_object(&mut self) -> bool {
        self.pos += 1;
        if self.expect(b'}') {
            return true;
        }
        loop {
            if self.parse_str().is_none() || !self.expect(b':') || !self.skip_value() {
                return false;
            }
            if !self.expect(b',') {
                return self.expect(b'}');
            }
        }
    }

    fn skip_array(&mut self) -> bool {
        self.pos += 1;
        if self.expect(b']') {
            return true;
        }
        loop {
            if !self.skip_value() {
                return false;
            }
            if !self.expect(b',') {
                return self.expect(b']');
            }
        }
    }

    fn skip_atom(&mut self) -> bool {
        while let Some(b) = self.peek() {
            if matches!(b, b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r') {
                break;
            }
            self.pos += 1;
        }
        true
    }

    fn skip_value(&mut self) -> bool {
        self.skip_ws();
        match self.peek() {
            None => false,
            Some(b'"') => self.parse_str().is_some(),
            Some(b'{') => self.skip_object(),
            Some(b'[') => self.skip_array(),
            Some(_) => self.skip_atom(),
        }
    }

    fn enter_key(&mut self, target: &str) -> bool {
        if !self.expect(b'{') || self.expect(b'}') {
            return false;
        }
        loop {
            let Some(key) = self.parse_str() else { return false; };
            if !self.expect(b':') {
                return false;
            }
            if key == target {
                return true;
            }
            if !self.skip_value() || !self.expect(b',') {
                return false;
            }
        }
    }
}

fn json_get_path<'a>(doc: &'a str, path: &[&str]) -> Option<&'a str> {
    let mut p = Parser::new(doc);
    for &seg in path {
        if !p.enter_key(seg) {
            return None;
        }
    }
    p.parse_str()
}

fn main() {
    let payload = r#"{"service":{"region":"us-east-1","replicas":4,"owner":{"team":"core"}}}"#;
    match json_get_path(payload, &["service", "owner", "team"]) {
        Some(v) => println!("Ok \"{v}\""),
        None => println!("Err NotFound"),
    }
}
