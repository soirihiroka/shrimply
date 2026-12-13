//! Logical names for Ebi sources stored inside a project.
use shrimply_project_document::project::Project;
use std::path::Path;

fn require_ebi_directory(project: &Project) -> Result<(), String> {
    if project.text_files.get("ebi").is_some() || project.asset_files.contains_key("ebi") {
        return Err("The project path ebi is already a file".into());
    }
    Ok(())
}

pub fn create(project: &mut Project) -> Result<(), String> {
    require_ebi_directory(project)?;
    let path = (1..)
        .map(|index| {
            if index == 1 {
                "ebi/untitled.ebi".to_owned()
            } else {
                format!("ebi/untitled-{index}.ebi")
            }
        })
        .find(|path| !project.project_path_conflicts(path))
        .expect("an unused Ebi path is available");
    project.text_files.write(path, "wait(1s)\n".into(), None)?;
    Ok(())
}

pub fn prefix(project: &Project, source: &Path, dependencies: &[String]) -> Result<String, String> {
    require_ebi_directory(project)?;
    let stem = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("scene");
    let stem = sanitized_name(stem);
    let prefix = (1..)
        .map(|index| {
            if index == 1 {
                "ebi".into()
            } else {
                format!("ebi/{stem}-{index}")
            }
        })
        .find(|prefix: &String| {
            dependencies.iter().all(|dependency| {
                let path = format!("{prefix}/{dependency}");
                !project.project_path_conflicts(&path)
            })
        })
        .expect("an Ebi import directory can be allocated");
    Ok(prefix)
}

pub(crate) fn sanitized_name(name: &str) -> String {
    let sanitized = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    if sanitized.is_empty() {
        "import".to_string()
    } else {
        sanitized
    }
}
