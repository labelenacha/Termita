//! Historial de comandos (plugin «Historial de comandos»).
//!
//! Cada comando que termina en cualquier pestaña (ver
//! [`SessionEvent::CommandFinished`](crate::session::SessionEvent)) se guarda
//! con su fecha y hora y su resultado: éxito si el estado de salida es 0.
//!
//! Se persiste en `~/.local/share/termita/history.tsv`, una línea por comando,
//! añadiendo al final para no reescribir el archivo:
//!
//! ```text
//! <segundos Unix>\t<estado de salida>\t<comando escapado>
//! ```
//!
//! En el comando se escapan `\`, tabuladores y saltos de línea (`\\`, `\t`,
//! `\n`), así cada entrada ocupa una sola línea.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use jiff::Timestamp;
use jiff::tz::TimeZone;

/// Cuántas entradas se guardan en memoria (las más recientes).
const MAX_ENTRIES: usize = 5000;

/// Un comando ejecutado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub command: String,
    /// Cuándo terminó.
    pub finished_at: Timestamp,
    /// Estado de salida de la shell (`$status` de fish).
    pub status: i32,
}

impl Entry {
    /// ¿Terminó bien (`true`) o con error (`false`)?
    pub fn succeeded(&self) -> bool {
        self.status == 0
    }

    /// Fecha y hora local, p. ej. `08/12/2026 07:21:34`.
    pub fn local_time(&self, tz: &TimeZone) -> String {
        self.finished_at
            .to_zoned_datetime(tz.clone())
            .strftime("%d/%m/%Y %H:%M:%S")
            .to_string()
    }

    fn to_line(&self) -> String {
        format!(
            "{}\t{}\t{}\n",
            self.finished_at.as_second(),
            self.status,
            escape(&self.command)
        )
    }

    fn from_line(line: &str) -> Option<Self> {
        let mut fields = line.splitn(3, '\t');
        let seconds = fields.next()?.parse().ok()?;
        let status = fields.next()?.parse().ok()?;
        let command = unescape(fields.next()?)?;
        Some(Self {
            command,
            finished_at: Timestamp::from_second(seconds).ok()?,
            status,
        })
    }
}

/// Historial compartido por todas las pestañas y ventanas.
#[derive(Debug)]
pub struct History {
    /// De la más antigua a la más reciente.
    entries: Vec<Entry>,
    /// Archivo donde se guarda; `None` si no hay directorio de datos.
    path: Option<PathBuf>,
    /// Zona horaria del sistema, para mostrar las horas.
    time_zone: TimeZone,
}

impl History {
    /// Ruta del archivo (`~/.local/share/termita/history.tsv` en Linux).
    pub fn default_path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "termita")
            .map(|dirs| dirs.data_dir().join("history.tsv"))
    }

    /// Carpeta donde se exporta: la de documentos del usuario o, sin ella,
    /// su carpeta personal.
    pub fn export_dir() -> Option<PathBuf> {
        let dirs = directories::UserDirs::new()?;
        Some(
            dirs.document_dir()
                .unwrap_or_else(|| dirs.home_dir())
                .to_path_buf(),
        )
    }

    /// Carga el historial guardado. Si no se puede leer, empieza vacío
    /// (avisando en el log).
    pub fn load() -> Self {
        Self::load_from(Self::default_path())
    }

    fn load_from(path: Option<PathBuf>) -> Self {
        let mut entries = Vec::new();
        if let Some(path) = &path {
            match std::fs::read_to_string(path) {
                Ok(text) => entries = parse(&text),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => tracing::warn!("no se pudo leer {}: {err}", path.display()),
            }
        }
        Self {
            entries,
            path,
            time_zone: TimeZone::system(),
        }
    }

    /// Entradas de la más reciente a la más antigua.
    pub fn newest_first(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().rev()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn time_zone(&self) -> &TimeZone {
        &self.time_zone
    }

    /// Registra un comando que acaba de terminar y lo añade al archivo.
    pub fn record(&mut self, command: String, status: i32) {
        let entry = Entry {
            command,
            finished_at: Timestamp::now(),
            status,
        };
        if let Some(path) = &self.path
            && let Err(err) = append(path, &entry)
        {
            tracing::warn!("no se pudo guardar el historial: {err:#}");
        }
        self.entries.push(entry);
        trim(&mut self.entries);
    }

    /// Guarda una copia legible del historial en `dir`, en un archivo nuevo
    /// con la fecha en el nombre (`termita-historial-2026-12-08_072134.fish`).
    /// Devuelve la ruta del archivo creado.
    pub fn export_to(&self, dir: &Path) -> Result<PathBuf> {
        let now = Timestamp::now().to_zoned_datetime(self.time_zone.clone());
        let name = format!("termita-historial-{}.fish", now.strftime("%Y-%m-%d_%H%M%S"));
        let path = dir.join(name);
        std::fs::create_dir_all(dir)
            .with_context(|| format!("no se pudo crear {}", dir.display()))?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .with_context(|| format!("no se pudo crear {}", path.display()))?;
        file.write_all(self.export_text().as_bytes())
            .with_context(|| format!("no se pudo escribir {}", path.display()))?;
        Ok(path)
    }

    /// Texto de la exportación: un script de `fish` con los comandos, del más
    /// antiguo al más reciente, cada uno tras un comentario con su fecha y,
    /// si falló, su código de salida.
    fn export_text(&self) -> String {
        let mut out = String::from("# Historial de comandos de Termita\n\n");
        for entry in &self.entries {
            out.push_str("# ");
            out.push_str(&entry.local_time(&self.time_zone));
            if !entry.succeeded() {
                out.push_str(&format!("  ·  código {}", entry.status));
            }
            out.push('\n');
            out.push_str(&entry.command);
            out.push('\n');
        }
        out
    }
}

/// Lee las líneas del archivo, ignorando las que estén mal formadas.
fn parse(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = text.lines().filter_map(Entry::from_line).collect();
    trim(&mut entries);
    entries
}

fn trim(entries: &mut Vec<Entry>) {
    if entries.len() > MAX_ENTRIES {
        entries.drain(..entries.len() - MAX_ENTRIES);
    }
}

fn append(path: &Path, entry: &Entry) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .with_context(|| format!("no se pudo crear {}", dir.display()))?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .with_context(|| format!("no se pudo abrir {}", path.display()))?;
    file.write_all(entry.to_line().as_bytes())
        .with_context(|| format!("no se pudo escribir {}", path.display()))
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out
}

/// Inversa de [`escape`]. `None` si hay un escape desconocido.
fn unescape(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next()? {
            '\\' => '\\',
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            _ => return None,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(command: &str, seconds: i64, status: i32) -> Entry {
        Entry {
            command: command.to_owned(),
            finished_at: Timestamp::from_second(seconds).unwrap(),
            status,
        }
    }

    #[test]
    fn ida_y_vuelta_por_linea() {
        for e in [
            entry("ls -la", 1_765_000_000, 0),
            entry("false", 1, 1),
            entry("echo 'a\tb'\nfor x in 1; echo \\$x; end", 2, 127),
        ] {
            let line = e.to_line();
            assert_eq!(line.matches('\n').count(), 1);
            assert_eq!(Entry::from_line(line.trim_end_matches('\n')), Some(e));
        }
    }

    #[test]
    fn ignora_lineas_mal_formadas() {
        let text = "10\t0\tls\nbasura\nx\t0\tls\n11\t1\tmal\\q\n12\t2\tcd\n";
        let entries = parse(text);
        assert_eq!(entries, vec![entry("ls", 10, 0), entry("cd", 12, 2)]);
    }

    #[test]
    fn exito_segun_el_estado() {
        assert!(entry("true", 0, 0).succeeded());
        assert!(!entry("false", 0, 1).succeeded());
    }

    #[test]
    fn hora_local() {
        let tz = TimeZone::fixed(jiff::tz::Offset::from_hours(-3).unwrap());
        // 2026-12-08 10:21:34 UTC
        assert_eq!(
            entry("ls", 1_796_725_294, 0).local_time(&tz),
            "08/12/2026 07:21:34"
        );
    }

    #[test]
    fn conserva_solo_las_mas_recientes() {
        let text: String = (0..MAX_ENTRIES as i64 + 3)
            .map(|i| format!("{i}\t0\tcmd{i}\n"))
            .collect();
        let entries = parse(&text);
        assert_eq!(entries.len(), MAX_ENTRIES);
        assert_eq!(entries[0].command, "cmd3");
    }

    #[test]
    fn exporta_un_script_legible() {
        let dir = std::env::temp_dir().join(format!("termita-export-{}", std::process::id()));
        let mut history = History::load_from(None);
        history.time_zone = TimeZone::UTC;
        history.entries = vec![
            entry("ls -la", 1_796_725_294, 0),
            entry("false", 1_796_725_300, 1),
        ];
        let path = history.export_to(&dir).unwrap();
        assert!(path.starts_with(&dir));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# Historial de comandos de Termita\n\n\
             # 08/12/2026 10:21:34\nls -la\n\
             # 08/12/2026 10:21:40  ·  código 1\nfalse\n"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn guarda_y_recarga_desde_disco() {
        let dir = std::env::temp_dir().join(format!("termita-history-{}", std::process::id()));
        let path = dir.join("sub").join("history.tsv");
        let mut history = History::load_from(Some(path.clone()));
        assert!(history.is_empty());
        history.record("true".into(), 0);
        history.record("false".into(), 1);

        let reloaded = History::load_from(Some(path));
        let commands: Vec<_> = reloaded
            .newest_first()
            .map(|e| (e.command.as_str(), e.succeeded()))
            .collect();
        assert_eq!(commands, vec![("false", false), ("true", true)]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
