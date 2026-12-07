use crate::common::{fam, project};

#[test]
fn a_bad_project_file_prints_its_problem_and_exits_1() {
    let dir = project(&[("fam.project", b"language\n")]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_language_line", run.stdout);
}

#[test]
fn a_project_file_that_isnt_utf8_prints_its_problem_and_exits_1() {
    let dir = project(&[("fam.project", b"language 0.1\n\xff\n")]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_not_utf8", run.stdout);
}
