//! A Branch compares one bare name. There is no quoting, interpolation or evaluation.

const INVALID: &str = "Invalid condition";

pub(super) fn decide(predicate: &str, branch: &str) -> Result<bool, &'static str> {
    let comparison = match predicate.trim() {
        "true" => return Ok(true),
        "false" => return Ok(false),
        text => text.strip_prefix("branch").ok_or(INVALID)?.trim_start(),
    };
    let (equal, name) = if let Some(name) = comparison.strip_prefix("==") {
        (true, name.trim_start())
    } else if let Some(name) = comparison.strip_prefix("!=") {
        (false, name.trim_start())
    } else {
        return Err(INVALID);
    };
    if name.is_empty()
        || name.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(
                    c,
                    '=' | '!' | '<' | '>' | '&' | '|' | '"' | '\'' | '`' | ';' | '(' | ')'
                )
        })
    {
        return Err(INVALID);
    }
    Ok((branch == name) == equal)
}

#[cfg(test)]
mod tests {
    use super::decide;

    #[test]
    fn constants_ignore_the_input_but_comparisons_use_it_verbatim() {
        assert_eq!(decide(" true ", ""), Ok(true));
        assert_eq!(decide("\tfalse", "false"), Ok(false));
        assert_eq!(decide("branch == true", "main"), Ok(false));
        assert_eq!(
            decide("  branch\t==  feature/a-b  ", "feature/a-b"),
            Ok(true)
        );
        let release = "release/日本語_1.2";
        assert_eq!(decide("branch!=release/日本語_1.2", release), Ok(false));
        assert_eq!(decide("branch != Main", "main"), Ok(true));
        assert_eq!(decide("branch==main", " main "), Ok(false));
    }

    #[test]
    fn malformed_predicates_fail_instead_of_selecting_no() {
        for predicate in [
            "",
            "True",
            "false == false",
            "branch",
            "branchName == main",
            "Branch == main",
            "branch = main",
            "branch === main",
            "branch !=  ",
            "branch == two words",
            "branch == main\tother",
            "branch == main!=other",
            "branch != main==other",
            "branch == main||true",
            "branch == \"main\"",
            "branch == call()",
        ] {
            assert!(decide(predicate, "main").is_err(), "{predicate:?}");
        }
    }
}
