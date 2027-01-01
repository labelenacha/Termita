//! Árbol de carpetas del panel lateral, independiente de la interfaz.
//!
//! La raíz es el directorio de trabajo de la shell: al hacer `cd`, el árbol
//! pasa a mostrar solo esa carpeta. Con [`FileTree::go_up`] se puede subir la
//! raíz a mano. Las carpetas se leen al expandirlas.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use ignore::WalkBuilder;

/// Qué entradas se muestran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreeOptions {
    /// Mostrar archivos y carpetas ocultos (los que empiezan por `.`).
    pub show_hidden: bool,
    /// Ocultar lo que excluyen `.gitignore`, `.ignore` y similares.
    pub respect_gitignore: bool,
}

impl Default for TreeOptions {
    fn default() -> Self {
        Self {
            show_hidden: false,
            respect_gitignore: true,
        }
    }
}

/// Un archivo o carpeta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
}

/// Una fila visible del árbol, en orden de arriba abajo.
#[derive(Debug, Clone, Copy)]
pub struct Row<'a> {
    pub entry: &'a Entry,
    /// Profundidad respecto a la raíz (0 = hijos directos de la raíz).
    pub depth: usize,
    pub expanded: bool,
}

#[derive(Debug)]
pub struct FileTree {
    options: TreeOptions,
    root: PathBuf,
    cwd: PathBuf,
    /// Carpetas expandidas. Se conservan al cambiar de raíz, así al volver a
    /// un proyecto se encuentra como se dejó.
    expanded: HashSet<PathBuf>,
    /// Contenido leído de cada carpeta visible.
    children: HashMap<PathBuf, Vec<Entry>>,
    selected: Option<PathBuf>,
}

impl FileTree {
    pub fn new(cwd: PathBuf, options: TreeOptions) -> Self {
        let mut tree = Self {
            options,
            root: PathBuf::new(),
            cwd: PathBuf::new(),
            expanded: HashSet::new(),
            children: HashMap::new(),
            selected: None,
        };
        tree.follow(cwd);
        tree
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    pub fn selected(&self) -> Option<&Path> {
        self.selected.as_deref()
    }

    /// Sigue un nuevo directorio de trabajo, que pasa a ser la raíz. Devuelve
    /// `false` si no cambió.
    pub fn follow(&mut self, cwd: PathBuf) -> bool {
        if cwd == self.cwd {
            return false;
        }
        if cwd != self.root {
            self.children.clear();
            self.root = cwd.clone();
        }
        self.selected = None;
        self.cwd = cwd;
        self.load_visible();
        true
    }

    /// ¿Tiene la raíz una carpeta superior?
    pub fn can_go_up(&self) -> bool {
        self.root.parent().is_some()
    }

    /// Sube la raíz a su carpeta superior. La raíz anterior queda expandida
    /// para no perder de vista dónde se estaba. Dura hasta el próximo cambio
    /// de directorio de la shell, que vuelve a fijar la raíz.
    pub fn go_up(&mut self) -> bool {
        let Some(parent) = self.root.parent().map(Path::to_path_buf) else {
            return false;
        };
        let previous = std::mem::replace(&mut self.root, parent);
        self.expanded.insert(previous);
        self.children.clear();
        self.load_visible();
        true
    }

    /// Selecciona una entrada; si es una carpeta, además la expande o colapsa.
    pub fn activate(&mut self, path: &Path) {
        self.selected = Some(path.to_path_buf());
        if !path.is_dir() {
            return;
        }
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_path_buf());
            self.load_visible();
        }
    }

    /// Ruta de una entrada relativa al directorio de trabajo de la shell, con
    /// `..` si queda fuera de él (tras subir la raíz del árbol).
    pub fn relative_path(&self, path: &Path) -> PathBuf {
        relative_to(path, &self.cwd)
    }

    /// Selecciona una entrada sin expandirla ni colapsarla.
    pub fn select(&mut self, path: &Path) {
        self.selected = Some(path.to_path_buf());
    }

    /// Vuelve a leer del disco todas las carpetas visibles.
    pub fn refresh(&mut self) {
        self.children.clear();
        self.load_visible();
    }

    /// Filas visibles, en el orden en que se dibujan.
    pub fn rows(&self) -> Vec<Row<'_>> {
        let mut rows = Vec::new();
        self.push_rows(&self.root, 0, &mut rows);
        rows
    }

    fn push_rows<'a>(&'a self, dir: &Path, depth: usize, rows: &mut Vec<Row<'a>>) {
        let Some(entries) = self.children.get(dir) else {
            return;
        };
        for entry in entries {
            let expanded = entry.is_dir && self.expanded.contains(&entry.path);
            rows.push(Row {
                entry,
                depth,
                expanded,
            });
            if expanded {
                self.push_rows(&entry.path, depth + 1, rows);
            }
        }
    }

    /// Lee las carpetas visibles que aún no se han leído.
    fn load_visible(&mut self) {
        let mut pending = vec![self.root.clone()];
        while let Some(dir) = pending.pop() {
            let entries = self
                .children
                .entry(dir.clone())
                .or_insert_with(|| list_dir(&dir, self.options));
            pending.extend(
                entries
                    .iter()
                    .filter(|entry| entry.is_dir && self.expanded.contains(&entry.path))
                    .map(|entry| entry.path.clone()),
            );
        }
    }
}

/// Contenido de una carpeta: primero las carpetas, luego los archivos, cada
/// grupo por nombre sin distinguir mayúsculas. Lo ilegible se omite.
pub fn list_dir(dir: &Path, options: TreeOptions) -> Vec<Entry> {
    let ignore = options.respect_gitignore;
    let walker = WalkBuilder::new(dir)
        .max_depth(Some(1))
        .hidden(!options.show_hidden)
        .ignore(ignore)
        .git_ignore(ignore)
        .git_global(ignore)
        .git_exclude(ignore)
        .parents(ignore)
        .build();

    let mut entries: Vec<Entry> = walker
        .filter_map(Result::ok)
        .filter(|entry| entry.depth() == 1 && entry.file_name() != ".git")
        .map(|entry| Entry {
            name: entry.file_name().to_string_lossy().into_owned(),
            // `Path::is_dir` sigue los enlaces simbólicos.
            is_dir: entry.path().is_dir(),
            path: entry.into_path(),
        })
        .collect();
    entries.sort_by(compare_entries);
    entries
}

fn compare_entries(a: &Entry, b: &Entry) -> Ordering {
    b.is_dir
        .cmp(&a.is_dir)
        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        .then_with(|| a.name.cmp(&b.name))
}

/// `path` relativa a la carpeta `base`; las dos, absolutas.
fn relative_to(path: &Path, base: &Path) -> PathBuf {
    let common = path
        .components()
        .zip(base.components())
        .take_while(|(a, b)| a == b)
        .count();
    let up = base.components().skip(common).map(|_| Component::ParentDir);
    let relative: PathBuf = up.chain(path.components().skip(common)).collect();
    if relative.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        relative
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_path_inside_and_outside_the_base() {
        let relative = |path: &str, base: &str| relative_to(Path::new(path), Path::new(base));
        assert_eq!(relative("/a/b/c.txt", "/a/b"), Path::new("c.txt"));
        assert_eq!(relative("/a/b/d/c.txt", "/a/b"), Path::new("d/c.txt"));
        assert_eq!(relative("/a/c.txt", "/a/b"), Path::new("../c.txt"));
        assert_eq!(relative("/a/bc/x", "/a/b/d"), Path::new("../../bc/x"));
        assert_eq!(relative("/a/x", "/"), Path::new("a/x"));
        assert_eq!(relative("/a/b", "/a/b"), Path::new("."));
    }
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

    /// Carpeta temporal que se borra al terminar el test.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, AtomicOrdering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("termita-tree-{}-{n}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            // Rutas canónicas, como las que da `/proc/<pid>/cwd`.
            Self(path.canonicalize().unwrap())
        }

        fn dir(&self, rel: &str) -> PathBuf {
            let path = self.0.join(rel);
            fs::create_dir_all(&path).unwrap();
            path
        }

        fn file(&self, rel: &str, contents: &str) {
            let path = self.0.join(rel);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn names(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|e| e.name.as_str()).collect()
    }

    fn visible(tree: &FileTree) -> Vec<String> {
        tree.rows()
            .iter()
            .map(|row| format!("{}{}", "  ".repeat(row.depth), row.entry.name))
            .collect()
    }

    #[test]
    fn carpetas_primero_y_orden_alfabetico() {
        let tmp = TempDir::new();
        tmp.file("b.txt", "");
        tmp.file("A.txt", "");
        tmp.dir("zeta");
        tmp.dir("Alfa");

        let entries = list_dir(&tmp.0, TreeOptions::default());
        assert_eq!(names(&entries), ["Alfa", "zeta", "A.txt", "b.txt"]);
        assert!(entries[0].is_dir && !entries[2].is_dir);
    }

    #[test]
    fn ocultos_solo_si_se_piden() {
        let tmp = TempDir::new();
        tmp.file(".oculto", "");
        tmp.file("visible", "");

        let defecto = list_dir(&tmp.0, TreeOptions::default());
        assert_eq!(names(&defecto), ["visible"]);

        let todos = TreeOptions {
            show_hidden: true,
            ..TreeOptions::default()
        };
        assert_eq!(names(&list_dir(&tmp.0, todos)), [".oculto", "visible"]);
    }

    #[test]
    fn respeta_gitignore_y_nunca_muestra_git() {
        let tmp = TempDir::new();
        tmp.dir(".git");
        tmp.file(".gitignore", "target/\n*.log\n");
        tmp.dir("target");
        tmp.dir("src");
        tmp.file("debug.log", "");
        tmp.file("src/nested.log", "");
        tmp.file("src/main.rs", "");

        let opciones = TreeOptions {
            show_hidden: true,
            respect_gitignore: true,
        };
        assert_eq!(names(&list_dir(&tmp.0, opciones)), ["src", ".gitignore"]);
        // El .gitignore de la carpeta padre también cuenta.
        assert_eq!(names(&list_dir(&tmp.0.join("src"), opciones)), ["main.rs"]);

        let sin_filtro = TreeOptions {
            respect_gitignore: false,
            ..opciones
        };
        assert_eq!(
            names(&list_dir(&tmp.0, sin_filtro)),
            ["src", "target", ".gitignore", "debug.log"]
        );
    }

    #[test]
    fn la_raiz_es_el_directorio_de_trabajo() {
        let tmp = TempDir::new();
        tmp.dir(".git");
        tmp.file("README.md", "");
        tmp.file("src/main.rs", "");
        tmp.file("src/ui/view.rs", "");

        let mut tree = FileTree::new(tmp.0.clone(), TreeOptions::default());
        assert_eq!(visible(&tree), ["src", "README.md"]);

        // Al entrar en una subcarpeta, el árbol muestra solo esa carpeta,
        // aunque siga dentro del mismo repositorio.
        assert!(tree.follow(tmp.0.join("src")));
        assert_eq!(tree.root(), tmp.0.join("src"));
        assert_eq!(visible(&tree), ["ui", "main.rs"]);
        assert_eq!(tree.selected(), None);
    }

    #[test]
    fn expandir_y_colapsar_carpetas() {
        let tmp = TempDir::new();
        tmp.file("a/uno.txt", "");
        tmp.file("b/dos.txt", "");

        let mut tree = FileTree::new(tmp.0.clone(), TreeOptions::default());
        assert_eq!(visible(&tree), ["a", "b"]);

        tree.activate(&tmp.0.join("b"));
        assert_eq!(visible(&tree), ["a", "b", "  dos.txt"]);
        assert_eq!(tree.selected(), Some(tmp.0.join("b").as_path()));

        tree.activate(&tmp.0.join("b"));
        assert_eq!(visible(&tree), ["a", "b"]);

        // Un archivo solo se selecciona.
        tree.activate(&tmp.0.join("b"));
        tree.activate(&tmp.0.join("b/dos.txt"));
        assert_eq!(visible(&tree), ["a", "b", "  dos.txt"]);
        assert_eq!(tree.selected(), Some(tmp.0.join("b/dos.txt").as_path()));
    }

    #[test]
    fn seguir_otro_directorio_cambia_la_raiz_y_conserva_lo_expandido() {
        let tmp = TempDir::new();
        let uno = tmp.dir("uno");
        let dos = tmp.dir("dos");
        tmp.file("uno/carpeta/x.txt", "");
        tmp.file("dos/y.txt", "");

        let mut tree = FileTree::new(uno.clone(), TreeOptions::default());
        tree.activate(&uno.join("carpeta"));
        assert_eq!(visible(&tree), ["carpeta", "  x.txt"]);

        assert!(tree.follow(dos.clone()));
        assert!(!tree.follow(dos.clone()));
        assert_eq!(tree.root(), dos);
        assert_eq!(visible(&tree), ["y.txt"]);

        tree.follow(uno);
        assert_eq!(visible(&tree), ["carpeta", "  x.txt"]);
    }

    #[test]
    fn subir_a_la_carpeta_superior() {
        let tmp = TempDir::new();
        let proyecto = tmp.dir("proyecto");
        tmp.file("proyecto/a.txt", "");
        tmp.file("vecino.txt", "");

        let mut tree = FileTree::new(proyecto.clone(), TreeOptions::default());
        assert_eq!(visible(&tree), ["a.txt"]);

        assert!(tree.go_up());
        assert_eq!(tree.root(), tmp.0);
        assert_eq!(visible(&tree), ["proyecto", "  a.txt", "vecino.txt"]);
        // Sin cambio de directorio, la raíz se mantiene donde se subió.
        assert!(!tree.follow(proyecto.clone()));
        assert_eq!(tree.root(), tmp.0);

        let mut raiz = FileTree::new(PathBuf::from("/"), TreeOptions::default());
        assert!(!raiz.can_go_up());
        assert!(!raiz.go_up());
    }

    #[test]
    fn refrescar_lee_los_cambios_del_disco() {
        let tmp = TempDir::new();
        tmp.file("a.txt", "");
        let mut tree = FileTree::new(tmp.0.clone(), TreeOptions::default());
        assert_eq!(visible(&tree), ["a.txt"]);

        tmp.file("b.txt", "");
        assert_eq!(visible(&tree), ["a.txt"]);
        tree.refresh();
        assert_eq!(visible(&tree), ["a.txt", "b.txt"]);
    }
}
