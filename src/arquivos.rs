//! Procura arquivos PDF nas pastas do aparelho.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct ArquivoPdf {
    pub caminho: PathBuf,
    pub nome: String,
    pub pasta: String,
    /// Segundos desde 1970.
    pub modificado: u64,
}

#[derive(Clone, Debug)]
pub enum Item {
    Pasta(PathBuf, String),
    Pdf(ArquivoPdf),
}

fn eh_pdf(p: &Path) -> bool {
    p.extension().map(|e| e.eq_ignore_ascii_case("pdf")).unwrap_or(false)
}

fn info(p: &Path) -> ArquivoPdf {
    let modificado = std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    ArquivoPdf {
        caminho: p.to_path_buf(),
        nome: p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        pasta: p.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        modificado,
    }
}

/// PDFs das pastas indicadas (e subpastas, até 3 níveis), do mais novo para o mais antigo.
pub fn pdfs_recentes(pastas: &[PathBuf]) -> Vec<ArquivoPdf> {
    let mut out: Vec<ArquivoPdf> = Vec::new();
    let mut vistos = std::collections::HashSet::new();
    for p in pastas {
        varrer(p, 0, &mut out, &mut vistos);
    }
    out.sort_by(|a, b| b.modificado.cmp(&a.modificado).then(a.nome.cmp(&b.nome)));
    out.truncate(300);
    out
}

fn varrer(p: &Path, nivel: u32, out: &mut Vec<ArquivoPdf>, vistos: &mut std::collections::HashSet<PathBuf>) {
    if nivel > 3 || out.len() > 2000 {
        return;
    }
    let Ok(ler) = std::fs::read_dir(p) else { return };
    for e in ler.flatten() {
        let caminho = e.path();
        let Ok(tipo) = e.file_type() else { continue };
        if tipo.is_dir() {
            let nome = e.file_name();
            if !nome.to_string_lossy().starts_with('.') {
                varrer(&caminho, nivel + 1, out, vistos);
            }
        } else if eh_pdf(&caminho) {
            let real = std::fs::canonicalize(&caminho).unwrap_or_else(|_| caminho.clone());
            if vistos.insert(real) {
                out.push(info(&caminho));
            }
        }
    }
}

/// Conteúdo de uma pasta: subpastas e PDFs, em ordem alfabética.
pub fn listar_pasta(p: &Path) -> Result<Vec<Item>, String> {
    let ler = std::fs::read_dir(p).map_err(|_| "Não foi possível abrir esta pasta.".to_string())?;
    let mut pastas = Vec::new();
    let mut pdfs = Vec::new();
    for e in ler.flatten() {
        let caminho = e.path();
        let nome = e.file_name().to_string_lossy().to_string();
        if nome.starts_with('.') {
            continue;
        }
        match e.file_type() {
            Ok(t) if t.is_dir() => pastas.push(Item::Pasta(caminho, nome)),
            Ok(_) if eh_pdf(&caminho) => pdfs.push(Item::Pdf(info(&caminho))),
            _ => {}
        }
    }
    let chave = |i: &Item| match i {
        Item::Pasta(_, n) => n.to_lowercase(),
        Item::Pdf(a) => a.nome.to_lowercase(),
    };
    pastas.sort_by_key(chave);
    pdfs.sort_by_key(chave);
    pastas.extend(pdfs);
    Ok(pastas)
}

/// "31/07/2026 14:11" no horário de Brasília (UTC−3).
pub fn formatar_data(segundos: u64) -> String {
    if segundos == 0 {
        return String::new();
    }
    let s = segundos as i64 - 3 * 3600;
    let dias = s.div_euclid(86400);
    let resto = s.rem_euclid(86400);
    let (a, m, d) = civil(dias);
    format!("{d:02}/{m:02}/{a} {:02}:{:02}", resto / 3600, (resto % 3600) / 60)
}

/// Dias desde 1970-01-01 -> (ano, mês, dia). Algoritmo de Howard Hinnant.
fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn agora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn datas() {
        assert_eq!(formatar_data(0), "");
        // 2026-07-31 17:11 UTC = 14:11 em Brasília
        assert_eq!(formatar_data(1785517860), "31/07/2026 14:11");
        assert_eq!(formatar_data(951782400 + 3 * 3600), "29/02/2000 00:00");
    }
}
