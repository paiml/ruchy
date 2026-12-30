struct JsonCursor<'a> {
    buf: &'a [u8],
    idx: usize,
}

impl<'a> JsonCursor<'a> {
    fn new(s: &'a str) -> Self {
        Self { buf: s.as_bytes(), idx: 0 }
    }

    fn cur(&self) -> Option<u8> {
        self.buf.get(self.idx).copied()
    }

    fn ws(&mut self) {
        while matches!(self.cur(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.idx += 1;
        }
    }

    fn take(&mut self, c: u8) -> bool {
        self.ws();
        if self.cur() == Some(c) {
            self.idx += 1;
            true
        } else {
            false
        }
    }

    fn read_string(&mut self) -> Option<&'a str> {
        if !self.take(b'"') {
            return None;
        }
        let start = self.idx;
        while let Some(b) = self.cur() {
            if b == b'\\' {
                self.idx += 2;
            } else if b == b'"' {
                let s = std::str::from_utf8(&self.buf[start..self.idx]).ok()?;
                self.idx += 1;
                return Some(s);
            } else {
                self.idx += 1;
            }
        }
        None
    }

    fn skip_obj(&mut self) -> bool {
        self.idx += 1;
        if self.take(b'}') {
            return true;
        }
        loop {
            if self.read_string().is_none() || !self.take(b':') || !self.skip_any() {
                return false;
            }
            if !self.take(b',') {
                return self.take(b'}');
            }
        }
    }

    fn skip_arr(&mut self) -> bool {
        self.idx += 1;
        if self.take(b']') {
            return true;
        }
        loop {
            if !self.skip_any() {
                return false;
            }
            if !self.take(b',') {
                return self.take(b']');
            }
        }
    }

    fn skip_prim(&mut self) -> bool {
        while let Some(b) = self.cur() {
            if matches!(b, b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r') {
                break;
            }
            self.idx += 1;
        }
        true
    }

    fn skip_any(&mut self) -> bool {
        self.ws();
        match self.cur() {
            None => false,
            Some(b'"') => self.read_string().is_some(),
            Some(b'{') => self.skip_obj(),
            Some(b'[') => self.skip_arr(),
            Some(_) => self.skip_prim(),
        }
    }

    fn field(&mut self, name: &str) -> bool {
        if !self.take(b'{') {
            return false;
        }
        loop {
            let Some(k) = self.read_string() else { return false; };
            if !self.take(b':') {
                return false;
            }
            if k == name {
                return true;
            }
            if !self.skip_any() || !self.take(b',') {
                return false;
            }
        }
    }

    fn element(&mut self, target: usize) -> bool {
        if !self.take(b'[') {
            return false;
        }
        for i in 0..=target {
            if i == target {
                return true;
            }
            if !self.skip_any() || !self.take(b',') {
                return false;
            }
        }
        false
    }
}

fn main() {
    let manifest = r#"{"jobs":[{"id":"build","ms":120},{"id":"verify","ms":85},{"id":"pack","ms":40}]}"#;
    let mut c = JsonCursor::new(manifest);
    if c.field("jobs") && c.element(1) && c.field("id") {
        if let Some(v) = c.read_string() {
            println!("Ok \"{v}\"");
            return;
        }
    }
    println!("Err NotFound");
}
