//! Importação do layout a partir do PDF (planograma gerado pelo Excel).
//!
//! O PDF tem uma grade desenhada com linhas finas. Cada célula é uma posição
//! da geladeira com o nome de um corte. As primeiras linhas de cada grade são
//! títulos mesclados (ex.: "Auto Serviço Bovinos" e, abaixo, "Churrasco",
//! "Cortes Tradicionais"...). A linha de títulos mais próxima dos cortes define
//! a seção de cada coluna.
//!
//! Estratégia:
//! 1. Ler os caracteres com posição e as linhas da grade (retângulos finos).
//! 2. Montar as faixas (linhas da tabela) pelas linhas horizontais.
//! 3. Em cada faixa, as linhas verticais que a atravessam delimitam as células
//!    (células mescladas não têm linha vertical no meio).
//! 4. Faixa em que todas as células com texto ocupam 2+ colunas = linha de títulos.
//! 5. Demais células = cortes, lidos da esquerda para a direita e de cima para baixo,
//!    sem repetição.

use std::collections::HashSet;

use crate::leitor_pdf::{ler_paginas, Caractere, Pagina};

use crate::dados::{chave, limpar_nome};

/// Uma seção com seus cortes, na ordem do layout.
#[derive(Clone, Debug, PartialEq)]
pub struct SecaoImportada {
    pub nome: String,
    pub cortes: Vec<String>,
}

/// Resultado da leitura de um PDF.
#[derive(Clone, Debug, Default)]
pub struct Importacao {
    pub secoes: Vec<SecaoImportada>,
    /// Número da loja encontrado no nome do arquivo ou no título do PDF (ex.: "01").
    pub loja_sugerida: Option<String>,
    /// Nomes ignorados por já existirem (mesmo nome, ignorando maiúsculas/acentos).
    pub repetidos: usize,
}

impl Importacao {
    pub fn total(&self) -> usize {
        self.secoes.iter().map(|s| s.cortes.len()).sum()
    }
}

/// Lê o PDF e devolve as seções com os cortes, sem repetição.
pub fn importar_pdf(bytes: &[u8], nome_arquivo: &str) -> Result<Importacao, String> {
    // A biblioteca de PDF pode entrar em pânico com arquivos estranhos: protegemos o app.
    let bytes = bytes.to_vec();
    let nome = nome_arquivo.to_string();
    let r = std::panic::catch_unwind(move || importar_interno(&bytes, &nome));
    match r {
        Ok(r) => r,
        Err(_) => Err("Não foi possível ler este PDF.".into()),
    }
}

fn importar_interno(bytes: &[u8], nome_arquivo: &str) -> Result<Importacao, String> {
    let doc = lopdf::Document::load_mem(bytes).map_err(|e| format!("Arquivo PDF inválido ({e})."))?;
    if doc.is_encrypted() {
        return Err("O PDF está protegido por senha.".into());
    }

    let titulo_pdf = titulo_do_documento(&doc);

    let paginas = ler_paginas(&doc);

    let mut imp = Importacao::default();
    let mut vistos: HashSet<String> = HashSet::new();
    for pagina in &paginas {
        for (secao, corte) in ler_pagina(pagina) {
            let nome = limpar_nome(&corte);
            if nome.is_empty() {
                continue;
            }
            if !vistos.insert(chave(&nome)) {
                imp.repetidos += 1;
                continue;
            }
            let secao = limpar_nome(&secao);
            match imp.secoes.iter_mut().find(|s| chave(&s.nome) == chave(&secao)) {
                Some(s) => s.cortes.push(nome),
                None => imp.secoes.push(SecaoImportada { nome: secao, cortes: vec![nome] }),
            }
        }
    }

    if imp.total() == 0 {
        return Err("Nenhum corte encontrado. O PDF precisa ter texto (não pode ser foto/escaneado) e a grade do layout.".into());
    }

    imp.loja_sugerida = numero_loja(nome_arquivo).or_else(|| titulo_pdf.as_deref().and_then(numero_loja));
    Ok(imp)
}

fn titulo_do_documento(doc: &lopdf::Document) -> Option<String> {
    let info = doc.trailer.get(b"Info").ok()?;
    let info = match info {
        lopdf::Object::Reference(id) => doc.get_object(*id).ok()?,
        o => o,
    };
    let dict = info.as_dict().ok()?;
    let titulo = dict.get(b"Title").ok()?;
    match titulo {
        lopdf::Object::String(b, _) => Some(decodificar_texto_pdf(b)),
        _ => None,
    }
}

fn decodificar_texto_pdf(b: &[u8]) -> String {
    if b.len() >= 2 && b[0] == 0xFE && b[1] == 0xFF {
        let u: Vec<u16> = b[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u)
    } else {
        b.iter().map(|&c| c as char).collect()
    }
}

/// Procura "loja 1", "lj_1", "lj01", "Loja-03"... e devolve com 2 dígitos ("01").
pub fn numero_loja(texto: &str) -> Option<String> {
    let t = texto.to_lowercase();
    for marcador in ["loja", "lj"] {
        let mut inicio = 0;
        while let Some(p) = t[inicio..].find(marcador) {
            let depois = &t[inicio + p + marcador.len()..];
            let resto = depois.trim_start_matches([' ', '_', '-', '.', '#', 'º', '°']);
            let digitos: String = resto.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digitos.is_empty() && digitos.len() <= 4 {
                if let Ok(n) = digitos.parse::<u32>() {
                    return Some(crate::dados::formatar_loja(n));
                }
            }
            inicio += p + marcador.len();
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Montagem da grade
// ---------------------------------------------------------------------------

/// Agrupa valores próximos (diferença <= tol) e devolve a média de cada grupo, em ordem crescente.
fn agrupar(mut v: Vec<f64>, tol: f64) -> Vec<f64> {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut grupos: Vec<Vec<f64>> = Vec::new();
    for x in v {
        match grupos.last_mut() {
            Some(g) if x - *g.last().unwrap() <= tol => g.push(x),
            _ => grupos.push(vec![x]),
        }
    }
    grupos.into_iter().map(|g| g.iter().sum::<f64>() / g.len() as f64).collect()
}

struct Celula {
    x0: f64,
    x1: f64,
    /// Quantas colunas da grade a célula ocupa (mais de 1 = célula mesclada).
    colunas: usize,
    texto: String,
}

/// Devolve (seção, corte) na ordem de leitura.
fn ler_pagina(p: &Pagina) -> Vec<(String, String)> {
    const TOL: f64 = 1.0;
    if p.horizontais.is_empty() || p.verticais.is_empty() {
        return Vec::new();
    }
    // Linhas horizontais (de cima para baixo: y decrescente).
    let mut ys = agrupar(p.horizontais.iter().map(|s| s.pos).collect(), TOL);
    ys.reverse();
    let colunas_base = agrupar(p.verticais.iter().map(|s| s.pos).collect(), TOL);

    let mut resultado = Vec::new();
    // Seções vigentes: (x0, x1, nome).
    let mut secoes: Vec<(f64, f64, String)> = Vec::new();

    for faixa in ys.windows(2) {
        let (topo, base) = (faixa[0], faixa[1]);
        if topo - base < 2.0 {
            continue;
        }
        let meio = (topo + base) / 2.0;
        // Linhas verticais que atravessam esta faixa.
        let xs = agrupar(
            p.verticais.iter().filter(|s| s.ini - TOL <= meio && meio <= s.fim + TOL).map(|s| s.pos).collect(),
            TOL,
        );
        if xs.len() < 2 {
            continue;
        }
        // Só considera o trecho com linha horizontal em cima ou embaixo (evita juntar tabelas diferentes).
        let mut celulas: Vec<Celula> = Vec::new();
        for par in xs.windows(2) {
            let (x0, x1) = (par[0], par[1]);
            if x1 - x0 < 2.0 {
                continue;
            }
            let colunas = colunas_base.iter().filter(|&&c| c > x0 + TOL && c < x1 - TOL).count() + 1;
            let mut chars: Vec<&Caractere> =
                p.caracteres.iter().filter(|c| c.x > x0 && c.x < x1 && c.y < topo && c.y > base).collect();
            let texto = montar_texto(&mut chars);
            celulas.push(Celula { x0, x1, colunas, texto });
        }

        let com_texto: Vec<&Celula> = celulas.iter().filter(|c| !c.texto.trim().is_empty()).collect();
        if com_texto.is_empty() {
            continue;
        }
        let eh_titulo = com_texto.iter().all(|c| c.colunas >= 2);
        if eh_titulo {
            secoes = com_texto.iter().map(|c| (c.x0, c.x1, c.texto.trim().to_string())).collect();
            continue;
        }
        for c in com_texto {
            let centro = (c.x0 + c.x1) / 2.0;
            let secao = secoes
                .iter()
                .find(|s| centro >= s.0 - TOL && centro <= s.1 + TOL)
                .map(|s| s.2.clone())
                .unwrap_or_else(|| "Geral".to_string());
            resultado.push((secao, c.texto.clone()));
        }
    }
    resultado
}

/// Junta os caracteres de uma célula em texto: linhas de cima para baixo, letras da esquerda para a direita.
fn montar_texto(chars: &mut Vec<&Caractere>) -> String {
    if chars.is_empty() {
        return String::new();
    }
    chars.sort_by(|a, b| b.y.partial_cmp(&a.y).unwrap());
    let mut linhas: Vec<Vec<&Caractere>> = Vec::new();
    for c in chars.iter() {
        match linhas.last_mut() {
            Some(l) if (l[0].y - c.y).abs() <= l[0].tamanho.max(c.tamanho) * 0.5 => l.push(c),
            _ => linhas.push(vec![c]),
        }
    }
    let mut partes = Vec::new();
    for mut l in linhas {
        l.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
        let s: String = l.iter().map(|c| c.texto.as_str()).collect();
        partes.push(s.trim().to_string());
    }
    partes.join(" ")
}



#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numero_da_loja_no_nome() {
        assert_eq!(numero_loja("Planograma_Verona_Acougue_lj_1_c_pia.pdf").as_deref(), Some("01"));
        assert_eq!(numero_loja("Planograma Acougue Verona Loja 12.xlsm").as_deref(), Some("12"));
        assert_eq!(numero_loja("LOJA-03.pdf").as_deref(), Some("03"));
        assert_eq!(numero_loja("layout.pdf"), None);
    }

    #[test]
    fn pdf_invalido() {
        assert!(importar_pdf(b"isto nao e um pdf", "x.pdf").is_err());
    }

    /// Teste com um PDF real: LAYOUT_PDF_TESTE=caminho.pdf cargo test -- --nocapture
    #[test]
    fn pdf_de_exemplo() {
        let Ok(caminho) = std::env::var("LAYOUT_PDF_TESTE") else { return };
        let bytes = std::fs::read(&caminho).unwrap();
        let imp = importar_pdf(&bytes, &caminho).unwrap();
        println!("{} cortes, {} seções", imp.total(), imp.secoes.len());
        assert!(imp.total() > 0);
        let mut vistos = HashSet::new();
        for s in &imp.secoes {
            for c in &s.cortes {
                assert!(vistos.insert(chave(c)), "repetido: {c}");
            }
        }
    }
}
