//! Dados do app: lojas, cortes (com seção) e a conferência do dia.
//! Tudo fica salvo num arquivo JSON no próprio celular.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::importar::Importacao;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Corte {
    pub id: u64,
    pub nome: String,
    pub secao: String,
    /// Marcado na conferência (verde = abastecido).
    #[serde(default)]
    pub ok: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Loja {
    /// Número com 2 dígitos: "01", "02"...
    pub numero: String,
    /// Cortes na ordem do cadastro (ordem do layout).
    pub cortes: Vec<Corte>,
    /// Seções ocultas: não aparecem na conferência nem no texto exportado.
    #[serde(default)]
    pub ocultas: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Banco {
    pub lojas: Vec<Loja>,
    #[serde(default)]
    pub proximo_id: u64,
    #[serde(skip)]
    arquivo: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ordem {
    /// Ordem do cadastro (posição no layout).
    Cadastro,
    AZ,
    ZA,
}

// ---------------------------------------------------------------------------
// Texto
// ---------------------------------------------------------------------------

/// Remove espaços repetidos e nas pontas.
pub fn limpar_nome(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sem_acento(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        _ => c,
    }
}

/// Chave de comparação: minúsculas, sem acentos e sem espaços extras.
/// "Linguiça  TOSCANA" e "linguica toscana" têm a mesma chave.
pub fn chave(s: &str) -> String {
    limpar_nome(s).to_lowercase().chars().map(sem_acento).collect()
}

pub fn formatar_loja(n: u32) -> String {
    format!("{n:02}")
}

/// Normaliza o número digitado: "1" -> "01". Só aceita dígitos.
pub fn normalizar_loja(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() || !s.chars().all(|c| c.is_ascii_digit()) || s.len() > 4 {
        return None;
    }
    s.parse::<u32>().ok().map(formatar_loja)
}

fn numero_ordem(n: &str) -> u32 {
    n.parse().unwrap_or(u32::MAX)
}

// ---------------------------------------------------------------------------
// Banco
// ---------------------------------------------------------------------------

impl Banco {
    pub fn carregar(arquivo: &Path) -> Banco {
        let mut b: Banco = std::fs::read_to_string(arquivo)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        b.arquivo = Some(arquivo.to_path_buf());
        let maior = b.lojas.iter().flat_map(|l| l.cortes.iter().map(|c| c.id)).max().unwrap_or(0);
        if b.proximo_id <= maior {
            b.proximo_id = maior + 1;
        }
        b
    }

    /// Banco só em memória (testes).
    pub fn em_memoria() -> Banco {
        Banco { proximo_id: 1, ..Default::default() }
    }

    pub fn salvar(&self) -> Result<(), String> {
        let Some(arquivo) = &self.arquivo else { return Ok(()) };
        if let Some(pasta) = arquivo.parent() {
            let _ = std::fs::create_dir_all(pasta);
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = arquivo.with_extension("tmp");
        std::fs::write(&tmp, json).map_err(|e| format!("Erro ao salvar: {e}"))?;
        std::fs::rename(&tmp, arquivo).map_err(|e| format!("Erro ao salvar: {e}"))?;
        Ok(())
    }

    fn novo_id(&mut self) -> u64 {
        let id = self.proximo_id.max(1);
        self.proximo_id = id + 1;
        id
    }

    fn ordenar_lojas(&mut self) {
        self.lojas.sort_by_key(|l| numero_ordem(&l.numero));
    }

    pub fn loja(&self, numero: &str) -> Option<&Loja> {
        self.lojas.iter().find(|l| l.numero == numero)
    }

    pub fn loja_mut(&mut self, numero: &str) -> Option<&mut Loja> {
        self.lojas.iter_mut().find(|l| l.numero == numero)
    }

    pub fn adicionar_loja(&mut self, numero: &str) -> Result<String, String> {
        let n = normalizar_loja(numero).ok_or("Digite o número da loja (só números).")?;
        if self.loja(&n).is_some() {
            return Err(format!("A loja {n} já existe."));
        }
        self.lojas.push(Loja { numero: n.clone(), cortes: Vec::new(), ocultas: Vec::new() });
        self.ordenar_lojas();
        Ok(n)
    }

    pub fn renomear_loja(&mut self, atual: &str, novo: &str) -> Result<String, String> {
        let n = normalizar_loja(novo).ok_or("Digite o número da loja (só números).")?;
        if n != atual && self.loja(&n).is_some() {
            return Err(format!("A loja {n} já existe."));
        }
        let loja = self.loja_mut(atual).ok_or("Loja não encontrada.")?;
        loja.numero = n.clone();
        self.ordenar_lojas();
        Ok(n)
    }

    pub fn remover_loja(&mut self, numero: &str) {
        self.lojas.retain(|l| l.numero != numero);
    }

    pub fn adicionar_corte(&mut self, loja: &str, nome: &str, secao: &str) -> Result<(), String> {
        let id = self.novo_id();
        let l = self.loja_mut(loja).ok_or("Loja não encontrada.")?;
        l.adicionar_corte(id, nome, secao)
    }

    /// Substitui todos os cortes da loja pelos do PDF.
    /// Cortes que continuam no layout mantêm a marcação da conferência.
    pub fn aplicar_importacao(&mut self, loja: &str, imp: &Importacao) -> Result<(), String> {
        let mut ids = Vec::new();
        for _ in 0..imp.total() {
            ids.push(self.novo_id());
        }
        let l = self.loja_mut(loja).ok_or("Loja não encontrada.")?;
        let antigos = std::mem::take(&mut l.cortes);
        let mut ids = ids.into_iter();
        for s in &imp.secoes {
            for nome in &s.cortes {
                let id = ids.next().unwrap_or(0);
                let ok = antigos.iter().any(|a| a.ok && chave(&a.nome) == chave(nome));
                if l.adicionar_corte(id, nome, &s.nome).is_ok() && ok {
                    if let Some(c) = l.cortes.last_mut() {
                        c.ok = true;
                    }
                }
            }
        }
        l.limpar_ocultas();
        Ok(())
    }
}

impl Loja {
    pub fn titulo(&self) -> String {
        format!("Loja {}", self.numero)
    }

    fn nome_existe(&self, nome: &str, exceto: Option<u64>) -> bool {
        let k = chave(nome);
        self.cortes.iter().any(|c| Some(c.id) != exceto && chave(&c.nome) == k)
    }

    pub fn adicionar_corte(&mut self, id: u64, nome: &str, secao: &str) -> Result<(), String> {
        let nome = limpar_nome(nome);
        if nome.is_empty() {
            return Err("Digite o nome do corte.".into());
        }
        if self.nome_existe(&nome, None) {
            return Err(format!("\"{nome}\" já está cadastrado nesta loja."));
        }
        let secao = self.secao_canonica(secao);
        // Novo corte entra no fim da sua seção (mantém as seções agrupadas).
        let pos = self.cortes.iter().rposition(|c| chave(&c.secao) == chave(&secao)).map(|p| p + 1);
        let corte = Corte { id, nome, secao, ok: false };
        match pos {
            Some(p) => self.cortes.insert(p, corte),
            None => self.cortes.push(corte),
        }
        Ok(())
    }

    pub fn editar_corte(&mut self, id: u64, nome: &str, secao: &str) -> Result<(), String> {
        let nome = limpar_nome(nome);
        if nome.is_empty() {
            return Err("Digite o nome do corte.".into());
        }
        if self.nome_existe(&nome, Some(id)) {
            return Err(format!("\"{nome}\" já está cadastrado nesta loja."));
        }
        let secao = self.secao_canonica(secao);
        let idx = self.cortes.iter().position(|c| c.id == id).ok_or("Corte não encontrado.")?;
        let mudou_secao = chave(&self.cortes[idx].secao) != chave(&secao);
        let mut corte = self.cortes.remove(idx);
        corte.nome = nome;
        corte.secao = secao.clone();
        if mudou_secao {
            let pos = self.cortes.iter().rposition(|c| chave(&c.secao) == chave(&secao)).map(|p| p + 1);
            match pos {
                Some(p) => self.cortes.insert(p, corte),
                None => self.cortes.push(corte),
            }
        } else {
            self.cortes.insert(idx, corte);
        }
        Ok(())
    }

    pub fn remover_corte(&mut self, id: u64) {
        self.cortes.retain(|c| c.id != id);
        self.limpar_ocultas();
    }

    // ----------------------------------------------------------- Seções ocultas

    pub fn secao_oculta(&self, secao: &str) -> bool {
        let k = chave(secao);
        self.ocultas.iter().any(|s| chave(s) == k)
    }

    /// Oculta ou mostra a seção.
    pub fn alternar_secao(&mut self, secao: &str) {
        let k = chave(secao);
        if self.secao_oculta(secao) {
            self.ocultas.retain(|s| chave(s) != k);
        } else {
            self.ocultas.push(secao.to_string());
        }
    }

    pub fn mostrar_todas(&mut self) {
        self.ocultas.clear();
    }

    /// Esquece seções ocultas que não existem mais.
    fn limpar_ocultas(&mut self) {
        let existentes: Vec<String> = self.secoes().iter().map(|s| chave(s)).collect();
        self.ocultas.retain(|s| existentes.contains(&chave(s)));
    }

    fn visiveis(&self) -> impl Iterator<Item = &Corte> {
        self.cortes.iter().filter(|c| !self.secao_oculta(&c.secao))
    }

    /// (abastecidos, total) considerando só as seções visíveis.
    pub fn contagem(&self) -> (usize, usize) {
        (self.visiveis().filter(|c| c.ok).count(), self.visiveis().count())
    }

    /// Renomeia uma seção em todos os cortes dela.
    pub fn renomear_secao(&mut self, antiga: &str, nova: &str) -> Result<(), String> {
        let nova = limpar_nome(nova);
        if nova.is_empty() {
            return Err("Digite o nome da seção.".into());
        }
        let k = chave(antiga);
        // Se já existe outra seção com esse nome, usa a grafia dela (junta as duas).
        let nova = self
            .cortes
            .iter()
            .find(|c| chave(&c.secao) == chave(&nova) && chave(&c.secao) != k)
            .map(|c| c.secao.clone())
            .unwrap_or(nova);
        for c in self.cortes.iter_mut().filter(|c| chave(&c.secao) == k) {
            c.secao = nova.clone();
        }
        for s in self.ocultas.iter_mut().filter(|s| chave(s) == k) {
            *s = nova.clone();
        }
        let mut vistos = Vec::new();
        self.ocultas.retain(|s| {
            let novo = !vistos.contains(&chave(s));
            vistos.push(chave(s));
            novo
        });
        // Reagrupa mantendo a ordem de primeira aparição das seções.
        let secoes = self.secoes();
        let mut novos = Vec::with_capacity(self.cortes.len());
        for s in secoes {
            novos.extend(self.cortes.iter().filter(|c| c.secao == s).cloned());
        }
        self.cortes = novos;
        Ok(())
    }

    /// Usa a grafia já existente da seção (ignorando maiúsculas/acentos). Vazio = "Geral".
    fn secao_canonica(&self, secao: &str) -> String {
        let s = limpar_nome(secao);
        let s = if s.is_empty() { "Geral".to_string() } else { s };
        self.cortes.iter().find(|c| chave(&c.secao) == chave(&s)).map(|c| c.secao.clone()).unwrap_or(s)
    }

    /// Seções na ordem em que aparecem no layout.
    pub fn secoes(&self) -> Vec<String> {
        let mut v: Vec<String> = Vec::new();
        for c in &self.cortes {
            if !v.contains(&c.secao) {
                v.push(c.secao.clone());
            }
        }
        v
    }

    pub fn marcar(&mut self, id: u64) {
        if let Some(c) = self.cortes.iter_mut().find(|c| c.id == id) {
            c.ok = !c.ok;
        }
    }

    pub fn resetar(&mut self) {
        for c in &mut self.cortes {
            c.ok = false;
        }
    }

    pub fn marcados(&self) -> usize {
        self.cortes.iter().filter(|c| c.ok).count()
    }

    /// Lista para a tela: seções (na ordem do layout) com os cortes filtrados e ordenados.
    pub fn lista(&self, busca: &str, ordem: Ordem) -> Vec<(String, Vec<&Corte>)> {
        let termos: Vec<String> = chave(busca).split(' ').filter(|t| !t.is_empty()).map(String::from).collect();
        let mut out = Vec::new();
        for s in self.secoes() {
            let mut v: Vec<&Corte> = self
                .cortes
                .iter()
                .filter(|c| c.secao == s)
                .filter(|c| {
                    let k = chave(&c.nome);
                    termos.iter().all(|t| k.contains(t.as_str()))
                })
                .collect();
            match ordem {
                Ordem::Cadastro => {}
                Ordem::AZ => v.sort_by_key(|c| chave(&c.nome)),
                Ordem::ZA => {
                    v.sort_by_key(|c| chave(&c.nome));
                    v.reverse();
                }
            }
            if !v.is_empty() {
                out.push((s, v));
            }
        }
        out
    }

    /// Texto para copiar e colar com os cortes não marcados.
    pub fn texto_exportacao(&self) -> String {
        let mut t = format!(
            "Loja {}:\n\nConferência do layout da geladeira de autosserviço do açougue:\n\nCortes ausentes:\n",
            self.numero
        );
        let ausentes: Vec<&Corte> = self.visiveis().filter(|c| !c.ok).collect();
        if ausentes.is_empty() {
            t.push_str("- Nenhum");
        } else {
            let linhas: Vec<String> = ausentes.iter().map(|c| format!("- {}", c.nome)).collect();
            t.push_str(&linhas.join("\n"));
        }
        t
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::importar::SecaoImportada;

    fn banco_com_loja() -> Banco {
        let mut b = Banco::em_memoria();
        b.adicionar_loja("1").unwrap();
        b
    }

    #[test]
    fn numero_da_loja_com_dois_digitos() {
        let mut b = Banco::em_memoria();
        assert_eq!(b.adicionar_loja("3").unwrap(), "03");
        assert_eq!(b.adicionar_loja("12").unwrap(), "12");
        assert!(b.adicionar_loja("03").is_err());
        assert!(b.adicionar_loja("abc").is_err());
        b.adicionar_loja("2").unwrap();
        let nums: Vec<&str> = b.lojas.iter().map(|l| l.numero.as_str()).collect();
        assert_eq!(nums, ["02", "03", "12"]);
    }

    #[test]
    fn nao_repete_nomes() {
        let mut b = banco_com_loja();
        b.adicionar_corte("01", "Picanha", "Churrasco").unwrap();
        assert!(b.adicionar_corte("01", "  picanha ", "Outra").is_err());
        b.adicionar_corte("01", "Linguiça", "Embutidos").unwrap();
        assert!(b.adicionar_corte("01", "LINGUICA", "Embutidos").is_err());
        assert_eq!(b.loja("01").unwrap().cortes.len(), 2);
    }

    #[test]
    fn editar_e_excluir() {
        let mut b = banco_com_loja();
        b.adicionar_corte("01", "Picanha", "Churrasco").unwrap();
        b.adicionar_corte("01", "Maminha", "Churrasco").unwrap();
        let l = b.loja_mut("01").unwrap();
        let id = l.cortes[0].id;
        assert!(l.editar_corte(id, "Maminha", "Churrasco").is_err());
        l.editar_corte(id, "Picanha Bovina", "churrasco").unwrap();
        assert_eq!(l.cortes[0].nome, "Picanha Bovina");
        assert_eq!(l.cortes[0].secao, "Churrasco");
        l.remover_corte(id);
        assert_eq!(l.cortes.len(), 1);
    }

    #[test]
    fn novo_corte_fica_na_sua_secao() {
        let mut b = banco_com_loja();
        b.adicionar_corte("01", "A", "S1").unwrap();
        b.adicionar_corte("01", "B", "S2").unwrap();
        b.adicionar_corte("01", "C", "s1").unwrap();
        let nomes: Vec<&str> = b.loja("01").unwrap().cortes.iter().map(|c| c.nome.as_str()).collect();
        assert_eq!(nomes, ["A", "C", "B"]);
    }

    #[test]
    fn busca_e_ordem() {
        let mut b = banco_com_loja();
        for n in ["Picanha Bovino", "Alcatra Bovino", "Maminha Bovino"] {
            b.adicionar_corte("01", n, "Bovinos").unwrap();
        }
        b.adicionar_corte("01", "Linguiça Toscana", "Embutidos").unwrap();
        let l = b.loja("01").unwrap();
        let nomes = |v: Vec<(String, Vec<&Corte>)>| -> Vec<String> {
            v.into_iter().flat_map(|(_, c)| c.into_iter().map(|c| c.nome.clone())).collect()
        };
        assert_eq!(nomes(l.lista("", Ordem::Cadastro))[0], "Picanha Bovino");
        assert_eq!(nomes(l.lista("", Ordem::AZ))[..3], ["Alcatra Bovino", "Maminha Bovino", "Picanha Bovino"]);
        assert_eq!(nomes(l.lista("", Ordem::ZA))[0], "Picanha Bovino");
        assert_eq!(nomes(l.lista("linguica", Ordem::Cadastro)), ["Linguiça Toscana"]);
        assert_eq!(nomes(l.lista("bov mam", Ordem::Cadastro)), ["Maminha Bovino"]);
        assert_eq!(l.lista("bovino", Ordem::Cadastro).len(), 1);
    }

    #[test]
    fn exportacao_e_reset() {
        let mut b = banco_com_loja();
        for n in ["Picanha", "Fraldinha", "Cupim"] {
            b.adicionar_corte("01", n, "Churrasco").unwrap();
        }
        let l = b.loja_mut("01").unwrap();
        let id = l.cortes[1].id;
        l.marcar(id);
        assert_eq!(
            l.texto_exportacao(),
            "Loja 01:\n\nConferência do layout da geladeira de autosserviço do açougue:\n\nCortes ausentes:\n- Picanha\n- Cupim"
        );
        l.resetar();
        assert_eq!(l.marcados(), 0);
        for c in l.cortes.clone() {
            l.marcar(c.id);
        }
        assert!(l.texto_exportacao().ends_with("Cortes ausentes:\n- Nenhum"));
    }

    #[test]
    fn importacao_mantem_marcados() {
        let mut b = banco_com_loja();
        b.adicionar_corte("01", "Picanha", "Churrasco").unwrap();
        b.adicionar_corte("01", "Velho", "Churrasco").unwrap();
        let id = b.loja("01").unwrap().cortes[0].id;
        b.loja_mut("01").unwrap().marcar(id);
        let imp = Importacao {
            secoes: vec![
                SecaoImportada { nome: "Churrasco".into(), cortes: vec!["PICANHA".into(), "Maminha".into()] },
                SecaoImportada { nome: "Aves".into(), cortes: vec!["Frango".into()] },
            ],
            ..Default::default()
        };
        b.aplicar_importacao("01", &imp).unwrap();
        let l = b.loja("01").unwrap();
        let nomes: Vec<&str> = l.cortes.iter().map(|c| c.nome.as_str()).collect();
        assert_eq!(nomes, ["PICANHA", "Maminha", "Frango"]);
        assert!(l.cortes[0].ok);
        assert_eq!(l.secoes(), ["Churrasco", "Aves"]);
        let mut ids: Vec<u64> = l.cortes.iter().map(|c| c.id).collect();
        ids.dedup();
        assert_eq!(ids.len(), 3);
    }

    #[test]
    fn salvar_e_carregar() {
        let dir = std::env::temp_dir().join(format!("layout-checker-teste-{}", std::process::id()));
        let arq = dir.join("dados.json");
        let mut b = Banco::carregar(&arq);
        b.adicionar_loja("5").unwrap();
        b.adicionar_corte("05", "Picanha", "Churrasco").unwrap();
        b.salvar().unwrap();
        let b2 = Banco::carregar(&arq);
        assert_eq!(b2.lojas, b.lojas);
        assert!(b2.proximo_id > b2.lojas[0].cortes[0].id);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn secoes_ocultas() {
        let mut b = banco_com_loja();
        b.adicionar_corte("01", "Picanha", "Churrasco").unwrap();
        b.adicionar_corte("01", "Frango", "Aves").unwrap();
        b.adicionar_corte("01", "Linguiça", "Embutidos").unwrap();
        let l = b.loja_mut("01").unwrap();
        l.alternar_secao("aves");
        l.alternar_secao("Embutidos");
        assert!(l.secao_oculta("Aves"));
        assert_eq!(l.contagem(), (0, 1));
        assert!(l.texto_exportacao().ends_with("Cortes ausentes:\n- Picanha"));
        l.alternar_secao("Embutidos");
        assert!(!l.secao_oculta("Embutidos"));
        assert!(l.texto_exportacao().ends_with("- Picanha\n- Linguiça"));
        l.renomear_secao("Aves", "Frangos").unwrap();
        assert!(l.secao_oculta("Frangos"));
        let id = l.cortes.iter().find(|c| c.nome == "Frango").unwrap().id;
        l.remover_corte(id);
        assert!(l.ocultas.is_empty());
        l.alternar_secao("Churrasco");
        l.alternar_secao("Embutidos");
        assert!(l.texto_exportacao().ends_with("- Nenhum"));
        l.mostrar_todas();
        assert_eq!(l.contagem(), (0, 2));
    }

    #[test]
    fn renomear_secao_junta() {
        let mut b = banco_com_loja();
        b.adicionar_corte("01", "A", "S1").unwrap();
        b.adicionar_corte("01", "B", "S2").unwrap();
        b.adicionar_corte("01", "C", "S3").unwrap();
        let l = b.loja_mut("01").unwrap();
        l.renomear_secao("S3", "s1").unwrap();
        assert_eq!(l.secoes(), ["S1", "S2"]);
        let nomes: Vec<&str> = l.cortes.iter().map(|c| c.nome.as_str()).collect();
        assert_eq!(nomes, ["A", "C", "B"]);
    }
}
