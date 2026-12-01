//! Leitor mínimo de conteúdo de PDF: extrai cada caractere com sua posição e os
//! trechos retos de linhas/retângulos (a grade do layout).
//!
//! Suporta o que planilhas exportadas para PDF usam: texto com fontes simples ou
//! CID (Identity-H) com tabela ToUnicode, caminhos retos (m/l/re/h), preenchimento
//! e contorno, matrizes (cm/Tm) e Form XObjects.

use std::collections::HashMap;

use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId};

/// Caractere com o centro aproximado em coordenadas da página (y cresce para cima).
#[derive(Clone, Debug)]
pub struct Caractere {
    pub x: f64,
    pub y: f64,
    pub tamanho: f64,
    pub texto: String,
}

/// Trecho de linha reta (horizontal ou vertical).
#[derive(Clone, Copy, Debug)]
pub struct Segmento {
    /// y para horizontal, x para vertical.
    pub pos: f64,
    pub ini: f64,
    pub fim: f64,
}

#[derive(Default, Debug)]
pub struct Pagina {
    pub caracteres: Vec<Caractere>,
    pub horizontais: Vec<Segmento>,
    pub verticais: Vec<Segmento>,
}

pub fn ler_paginas(doc: &Document) -> Vec<Pagina> {
    let mut paginas = Vec::new();
    for (_, id) in doc.get_pages() {
        let mut p = Pagina::default();
        if let (Ok(conteudo), Some(recursos)) = (doc.get_page_content(id), recursos_da_pagina(doc, id)) {
            let mut l = Leitor { doc, pagina: &mut p, fontes: HashMap::new() };
            l.executar(&conteudo, recursos, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0);
        }
        paginas.push(p);
    }
    paginas
}

// ---------------------------------------------------------------------------
// Utilidades
// ---------------------------------------------------------------------------

type Matriz = [f64; 6];

/// m1 × m2 (convenção do PDF: vetores-linha).
fn mult(m1: &Matriz, m2: &Matriz) -> Matriz {
    [
        m1[0] * m2[0] + m1[1] * m2[2],
        m1[0] * m2[1] + m1[1] * m2[3],
        m1[2] * m2[0] + m1[3] * m2[2],
        m1[2] * m2[1] + m1[3] * m2[3],
        m1[4] * m2[0] + m1[5] * m2[2] + m2[4],
        m1[4] * m2[1] + m1[5] * m2[3] + m2[5],
    ]
}

fn aplicar(m: &Matriz, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

fn num(o: &Object) -> f64 {
    match o {
        Object::Integer(i) => *i as f64,
        Object::Real(r) => *r as f64,
        _ => 0.0,
    }
}

fn resolver<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    match o {
        Object::Reference(id) => doc.get_object(*id).unwrap_or(o),
        _ => o,
    }
}

fn dict<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Dictionary> {
    match resolver(doc, o) {
        Object::Dictionary(d) => Some(d),
        Object::Stream(s) => Some(&s.dict),
        _ => None,
    }
}

fn recursos_da_pagina(doc: &Document, id: ObjectId) -> Option<&Dictionary> {
    let mut atual = doc.get_dictionary(id).ok()?;
    for _ in 0..32 {
        if let Ok(r) = atual.get(b"Resources") {
            return dict(doc, r);
        }
        let pai = atual.get(b"Parent").ok()?.as_reference().ok()?;
        atual = doc.get_dictionary(pai).ok()?;
    }
    None
}

// ---------------------------------------------------------------------------
// Fontes
// ---------------------------------------------------------------------------

struct Fonte {
    /// Códigos de 2 bytes (fontes compostas/Type0).
    dois_bytes: bool,
    larguras: HashMap<u32, f64>,
    largura_padrao: f64,
    unicode: HashMap<u32, String>,
}

impl Fonte {
    fn carregar(doc: &Document, d: &Dictionary) -> Fonte {
        let subtipo = d.get(b"Subtype").and_then(Object::as_name).unwrap_or(b"");
        let mut f = Fonte { dois_bytes: subtipo == b"Type0", larguras: HashMap::new(), largura_padrao: 0.0, unicode: HashMap::new() };

        if f.dois_bytes {
            f.largura_padrao = 1000.0;
            let desc = d
                .get(b"DescendantFonts")
                .ok()
                .map(|o| resolver(doc, o))
                .and_then(|o| o.as_array().ok())
                .and_then(|a| a.first())
                .and_then(|o| dict(doc, o));
            if let Some(desc) = desc {
                if let Ok(dw) = desc.get(b"DW") {
                    f.largura_padrao = num(resolver(doc, dw));
                }
                if let Some(w) = desc.get(b"W").ok().map(|o| resolver(doc, o)).and_then(|o| o.as_array().ok()) {
                    let mut i = 0;
                    while i < w.len() {
                        let primeiro = num(resolver(doc, &w[i])) as u32;
                        match w.get(i + 1).map(|o| resolver(doc, o)) {
                            Some(Object::Array(lista)) => {
                                for (k, l) in lista.iter().enumerate() {
                                    f.larguras.insert(primeiro + k as u32, num(resolver(doc, l)));
                                }
                                i += 2;
                            }
                            Some(ultimo) => {
                                let ultimo = num(ultimo) as u32;
                                let l = w.get(i + 2).map(|o| num(resolver(doc, o))).unwrap_or(f.largura_padrao);
                                for c in primeiro..=ultimo.min(primeiro + 65535) {
                                    f.larguras.insert(c, l);
                                }
                                i += 3;
                            }
                            None => break,
                        }
                    }
                }
            }
        } else {
            f.largura_padrao = 500.0;
            let primeiro = d.get(b"FirstChar").map(|o| num(resolver(doc, o)) as u32).unwrap_or(0);
            if let Some(w) = d.get(b"Widths").ok().map(|o| resolver(doc, o)).and_then(|o| o.as_array().ok()) {
                for (k, l) in w.iter().enumerate() {
                    f.larguras.insert(primeiro + k as u32, num(resolver(doc, l)));
                }
            }
        }

        if let Some(Object::Stream(s)) = d.get(b"ToUnicode").ok().map(|o| resolver(doc, o)) {
            let bytes = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
            f.unicode = ler_cmap(&bytes);
        }
        f
    }

    fn codigos(&self, bytes: &[u8]) -> Vec<u32> {
        if self.dois_bytes {
            bytes.chunks(2).map(|c| if c.len() == 2 { (c[0] as u32) << 8 | c[1] as u32 } else { c[0] as u32 }).collect()
        } else {
            bytes.iter().map(|&b| b as u32).collect()
        }
    }

    fn texto(&self, codigo: u32) -> String {
        if let Some(t) = self.unicode.get(&codigo) {
            return t.clone();
        }
        if self.dois_bytes {
            return String::new();
        }
        win_ansi(codigo as u8).to_string()
    }

    fn largura(&self, codigo: u32) -> f64 {
        self.larguras.get(&codigo).copied().unwrap_or(self.largura_padrao) / 1000.0
    }
}

fn win_ansi(b: u8) -> char {
    match b {
        0x80 => '€',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x96 => '–',
        0x97 => '—',
        _ => b as char,
    }
}

fn hex(s: &str) -> Vec<u8> {
    let s: Vec<u8> = s.bytes().filter(|b| b.is_ascii_hexdigit()).collect();
    s.chunks(2)
        .map(|c| {
            let t = std::str::from_utf8(c).unwrap_or("0");
            let t = if t.len() == 1 { format!("{t}0") } else { t.to_string() };
            u8::from_str_radix(&t, 16).unwrap_or(0)
        })
        .collect()
}

fn hex_num(s: &str) -> u32 {
    hex(s).iter().fold(0u32, |a, &b| a.wrapping_shl(8) | b as u32)
}

fn hex_texto(s: &str) -> String {
    let b = hex(s);
    let u: Vec<u16> = b.chunks(2).map(|c| if c.len() == 2 { u16::from_be_bytes([c[0], c[1]]) } else { c[0] as u16 }).collect();
    String::from_utf16_lossy(&u)
}

/// Lê bfchar/bfrange de uma CMap ToUnicode.
fn ler_cmap(bytes: &[u8]) -> HashMap<u32, String> {
    let texto = String::from_utf8_lossy(bytes);
    // Tokens: <hex>, [, ], palavras.
    let mut tokens: Vec<String> = Vec::new();
    let mut it = texto.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '<' => {
                let mut t = String::from("<");
                for d in it.by_ref() {
                    if d == '>' {
                        break;
                    }
                    t.push(d);
                }
                tokens.push(t);
            }
            '[' | ']' => tokens.push(c.to_string()),
            '%' => {
                for d in it.by_ref() {
                    if d == '\n' || d == '\r' {
                        break;
                    }
                }
            }
            c if c.is_whitespace() => {}
            _ => {
                let mut t = c.to_string();
                while let Some(&d) = it.peek() {
                    if d.is_whitespace() || d == '<' || d == '[' || d == ']' {
                        break;
                    }
                    t.push(d);
                    it.next();
                }
                tokens.push(t);
            }
        }
    }

    let mut mapa = HashMap::new();
    let mut i = 0;
    let h = |t: &String| t.starts_with('<');
    while i < tokens.len() {
        match tokens[i].as_str() {
            "beginbfchar" => {
                i += 1;
                while i + 1 < tokens.len() && tokens[i] != "endbfchar" {
                    if h(&tokens[i]) && h(&tokens[i + 1]) {
                        mapa.insert(hex_num(&tokens[i][1..]), hex_texto(&tokens[i + 1][1..]));
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            }
            "beginbfrange" => {
                i += 1;
                while i + 2 < tokens.len() && tokens[i] != "endbfrange" {
                    if !(h(&tokens[i]) && h(&tokens[i + 1])) {
                        i += 1;
                        continue;
                    }
                    let ini = hex_num(&tokens[i][1..]);
                    let fim = hex_num(&tokens[i + 1][1..]).min(ini + 65535);
                    if tokens[i + 2] == "[" {
                        let mut j = i + 3;
                        let mut c = ini;
                        while j < tokens.len() && tokens[j] != "]" {
                            if h(&tokens[j]) {
                                mapa.insert(c, hex_texto(&tokens[j][1..]));
                                c += 1;
                            }
                            j += 1;
                        }
                        i = j + 1;
                    } else if h(&tokens[i + 2]) {
                        let base = hex(&tokens[i + 2][1..]);
                        for (k, c) in (ini..=fim).enumerate() {
                            // Incrementa o último código UTF-16.
                            let mut b = base.clone();
                            let n = b.len();
                            if n >= 2 {
                                let v = u16::from_be_bytes([b[n - 2], b[n - 1]]).wrapping_add(k as u16);
                                let [x, y] = v.to_be_bytes();
                                b[n - 2] = x;
                                b[n - 1] = y;
                            }
                            let u: Vec<u16> =
                                b.chunks(2).map(|c| if c.len() == 2 { u16::from_be_bytes([c[0], c[1]]) } else { c[0] as u16 }).collect();
                            mapa.insert(c, String::from_utf16_lossy(&u));
                        }
                        i += 3;
                    } else {
                        i += 3;
                    }
                }
            }
            _ => i += 1,
        }
    }
    mapa
}

// ---------------------------------------------------------------------------
// Execução do conteúdo
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Estado {
    ctm: Matriz,
    // Estado de texto (faz parte do estado gráfico).
    fonte: Option<ObjectId>,
    fonte_nome: Vec<u8>,
    tamanho: f64,
    espaco_char: f64,
    espaco_palavra: f64,
    escala_h: f64,
    entrelinha: f64,
    elevacao: f64,
}

struct Leitor<'a> {
    doc: &'a Document,
    pagina: &'a mut Pagina,
    /// Fontes já carregadas, pela chave (id do objeto ou nome + endereço do dicionário de recursos).
    fontes: HashMap<String, Fonte>,
}

impl Leitor<'_> {
    fn chave_fonte(&mut self, recursos: &Dictionary, nome: &[u8]) -> Option<String> {
        let fontes = dict(self.doc, recursos.get(b"Font").ok()?)?;
        let obj = fontes.get(nome).ok()?;
        let chave = match obj {
            Object::Reference(id) => format!("{}:{}", id.0, id.1),
            _ => format!("{:p}:{}", fontes as *const _, String::from_utf8_lossy(nome)),
        };
        if !self.fontes.contains_key(&chave) {
            let d = dict(self.doc, obj)?;
            self.fontes.insert(chave.clone(), Fonte::carregar(self.doc, d));
        }
        Some(chave)
    }

    fn executar(&mut self, conteudo: &[u8], recursos: &Dictionary, ctm: Matriz, profundidade: u32) {
        if profundidade > 8 {
            return;
        }
        let Ok(content) = Content::decode(conteudo) else { return };

        let mut e = Estado {
            ctm,
            fonte: None,
            fonte_nome: Vec::new(),
            tamanho: 0.0,
            espaco_char: 0.0,
            espaco_palavra: 0.0,
            escala_h: 1.0,
            entrelinha: 0.0,
            elevacao: 0.0,
        };
        let mut pilha: Vec<Estado> = Vec::new();
        let mut chave_fonte: Option<String> = None;
        let mut pilha_fonte: Vec<Option<String>> = Vec::new();
        // Caminho atual: subcaminhos já em coordenadas da página; retângulos (re) separados.
        let mut subs: Vec<Vec<(f64, f64)>> = Vec::new();
        let mut tem_curva = false;
        let mut tm: Matriz = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let mut tlm: Matriz = tm;

        for op in &content.operations {
            let a = &op.operands;
            let n = |i: usize| a.get(i).map(num).unwrap_or(0.0);
            match op.operator.as_str() {
                "q" => {
                    pilha.push(e.clone());
                    pilha_fonte.push(chave_fonte.clone());
                }
                "Q" => {
                    if let Some(s) = pilha.pop() {
                        e = s;
                    }
                    if let Some(f) = pilha_fonte.pop() {
                        chave_fonte = f;
                    }
                }
                "cm" => {
                    let m = [n(0), n(1), n(2), n(3), n(4), n(5)];
                    e.ctm = mult(&m, &e.ctm);
                }
                // --- caminhos ---
                "m" => subs.push(vec![aplicar(&e.ctm, n(0), n(1))]),
                "l" => {
                    let p = aplicar(&e.ctm, n(0), n(1));
                    match subs.last_mut() {
                        Some(s) => s.push(p),
                        None => subs.push(vec![p]),
                    }
                }
                "c" | "v" | "y" => {
                    tem_curva = true;
                    let k = a.len();
                    if k >= 2 {
                        let p = aplicar(&e.ctm, n(k - 2), n(k - 1));
                        if let Some(s) = subs.last_mut() {
                            s.push(p);
                        }
                    }
                }
                "h" => {
                    if let Some(s) = subs.last_mut() {
                        if let Some(&p0) = s.first() {
                            s.push(p0);
                        }
                    }
                }
                "re" => {
                    let (x, y, w, h) = (n(0), n(1), n(2), n(3));
                    subs.push(vec![
                        aplicar(&e.ctm, x, y),
                        aplicar(&e.ctm, x + w, y),
                        aplicar(&e.ctm, x + w, y + h),
                        aplicar(&e.ctm, x, y + h),
                        aplicar(&e.ctm, x, y),
                    ]);
                }
                "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "S" | "s" | "n" => {
                    let o = op.operator.as_str();
                    if !tem_curva && o != "n" {
                        let preencher = !matches!(o, "S" | "s");
                        let contornar = matches!(o, "S" | "s" | "B" | "B*" | "b" | "b*");
                        for s in &subs {
                            if preencher {
                                self.preenchimento(s);
                            }
                            if contornar {
                                self.contorno(s);
                            }
                        }
                    }
                    subs.clear();
                    tem_curva = false;
                }
                // --- texto ---
                "BT" => {
                    tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                    tlm = tm;
                }
                "Tf" => {
                    e.fonte_nome = a.first().and_then(|o| o.as_name().ok()).unwrap_or(b"").to_vec();
                    e.tamanho = n(1);
                    e.fonte = None;
                    chave_fonte = self.chave_fonte(recursos, &e.fonte_nome);
                }
                "Tc" => e.espaco_char = n(0),
                "Tw" => e.espaco_palavra = n(0),
                "Tz" => e.escala_h = n(0) / 100.0,
                "TL" => e.entrelinha = n(0),
                "Ts" => e.elevacao = n(0),
                "Td" => {
                    tlm = mult(&[1.0, 0.0, 0.0, 1.0, n(0), n(1)], &tlm);
                    tm = tlm;
                }
                "TD" => {
                    e.entrelinha = -n(1);
                    tlm = mult(&[1.0, 0.0, 0.0, 1.0, n(0), n(1)], &tlm);
                    tm = tlm;
                }
                "Tm" => {
                    tlm = [n(0), n(1), n(2), n(3), n(4), n(5)];
                    tm = tlm;
                }
                "T*" => {
                    tlm = mult(&[1.0, 0.0, 0.0, 1.0, 0.0, -e.entrelinha], &tlm);
                    tm = tlm;
                }
                "Tj" | "'" | "\"" => {
                    if op.operator == "'" || op.operator == "\"" {
                        if op.operator == "\"" {
                            e.espaco_palavra = n(0);
                            e.espaco_char = n(1);
                        }
                        tlm = mult(&[1.0, 0.0, 0.0, 1.0, 0.0, -e.entrelinha], &tlm);
                        tm = tlm;
                    }
                    if let Some(Object::String(b, _)) = a.last() {
                        self.mostrar(&e, chave_fonte.as_deref(), b, &mut tm);
                    }
                }
                "TJ" => {
                    if let Some(Object::Array(itens)) = a.first() {
                        for item in itens {
                            match item {
                                Object::String(b, _) => self.mostrar(&e, chave_fonte.as_deref(), b, &mut tm),
                                o => {
                                    let tx = -num(o) / 1000.0 * e.tamanho * e.escala_h;
                                    tm = mult(&[1.0, 0.0, 0.0, 1.0, tx, 0.0], &tm);
                                }
                            }
                        }
                    }
                }
                // --- objetos externos ---
                "Do" => {
                    let Some(nome) = a.first().and_then(|o| o.as_name().ok()) else { continue };
                    let Some(xobjs) = recursos.get(b"XObject").ok().and_then(|o| dict(self.doc, o)) else { continue };
                    let Ok(obj) = xobjs.get(nome) else { continue };
                    if let Object::Stream(s) = resolver(self.doc, obj) {
                        if s.dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Form") {
                            let m = s
                                .dict
                                .get(b"Matrix")
                                .ok()
                                .and_then(|o| o.as_array().ok())
                                .filter(|v| v.len() == 6)
                                .map(|v| [num(&v[0]), num(&v[1]), num(&v[2]), num(&v[3]), num(&v[4]), num(&v[5])])
                                .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                            let rec = s.dict.get(b"Resources").ok().and_then(|o| dict(self.doc, o)).unwrap_or(recursos);
                            let conteudo = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
                            self.executar(&conteudo, rec, mult(&m, &e.ctm), profundidade + 1);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn mostrar(&mut self, e: &Estado, chave: Option<&str>, bytes: &[u8], tm: &mut Matriz) {
        let Some(fonte) = chave.and_then(|c| self.fontes.get(c)) else { return };
        let tfs = e.tamanho;
        let th = e.escala_h;
        for codigo in fonte.codigos(bytes) {
            let w0 = fonte.largura(codigo);
            let avanco = w0 * tfs * th;
            // Matriz do texto até a página.
            let trm = mult(tm, &e.ctm);
            let (cx, cy) = aplicar(&trm, avanco / 2.0, e.elevacao + tfs * 0.3);
            let (vx, vy) = (trm[2] * tfs, trm[3] * tfs);
            let tamanho = (vx * vx + vy * vy).sqrt();
            let texto = fonte.texto(codigo);
            if !texto.is_empty() {
                self.pagina.caracteres.push(Caractere { x: cx, y: cy, tamanho, texto });
            }
            let espaco = if !fonte.dois_bytes && codigo == 32 { e.espaco_palavra } else { 0.0 };
            let tx = (w0 * tfs + e.espaco_char + espaco) * th;
            *tm = mult(&[1.0, 0.0, 0.0, 1.0, tx, 0.0], tm);
        }
    }

    /// Retângulo fino preenchido = linha da grade.
    fn preenchimento(&mut self, s: &[(f64, f64)]) {
        if s.len() < 3 || !alinhado(s) {
            return;
        }
        let xa = s.iter().map(|p| p.0).fold(f64::MAX, f64::min);
        let xb = s.iter().map(|p| p.0).fold(f64::MIN, f64::max);
        let ya = s.iter().map(|p| p.1).fold(f64::MAX, f64::min);
        let yb = s.iter().map(|p| p.1).fold(f64::MIN, f64::max);
        let (w, h) = (xb - xa, yb - ya);
        const FINO: f64 = 2.0;
        const MINIMO: f64 = 4.0;
        if h <= FINO && w >= MINIMO {
            self.pagina.horizontais.push(Segmento { pos: (ya + yb) / 2.0, ini: xa, fim: xb });
        } else if w <= FINO && h >= MINIMO {
            self.pagina.verticais.push(Segmento { pos: (xa + xb) / 2.0, ini: ya, fim: yb });
        } else if w > FINO && h > FINO {
            // Retângulo contornado também desenha linhas; preenchido não (é fundo de célula).
        }
    }

    fn contorno(&mut self, s: &[(f64, f64)]) {
        if !alinhado(s) {
            return;
        }
        for w in s.windows(2) {
            let (a, b) = (w[0], w[1]);
            if (a.1 - b.1).abs() <= 0.5 && (a.0 - b.0).abs() >= 4.0 {
                self.pagina.horizontais.push(Segmento { pos: (a.1 + b.1) / 2.0, ini: a.0.min(b.0), fim: a.0.max(b.0) });
            } else if (a.0 - b.0).abs() <= 0.5 && (a.1 - b.1).abs() >= 4.0 {
                self.pagina.verticais.push(Segmento { pos: (a.0 + b.0) / 2.0, ini: a.1.min(b.1), fim: a.1.max(b.1) });
            }
        }
    }
}

fn alinhado(s: &[(f64, f64)]) -> bool {
    s.windows(2).all(|w| (w[0].0 - w[1].0).abs() < 0.5 || (w[0].1 - w[1].1).abs() < 0.5)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cmap_bfchar_e_bfrange() {
        let c = b"begincmap\n2 beginbfchar\n<0003> <0020>\n<0024> <00E7>\nendbfchar\n1 beginbfrange\n<0010> <0012> <0041>\nendbfrange\n1 beginbfrange\n<0020> <0021> [<0061> <0062>]\nendbfrange\nendcmap";
        let m = ler_cmap(c);
        assert_eq!(m[&3], " ");
        assert_eq!(m[&0x24], "ç");
        assert_eq!(m[&0x10], "A");
        assert_eq!(m[&0x12], "C");
        assert_eq!(m[&0x21], "b");
    }

    #[test]
    fn multiplicacao_de_matrizes() {
        let a = [2.0, 0.0, 0.0, 2.0, 10.0, 20.0];
        let b = [1.0, 0.0, 0.0, -1.0, 0.0, 100.0];
        let m = mult(&a, &b);
        assert_eq!(aplicar(&m, 1.0, 1.0), (12.0, 78.0));
    }
}
