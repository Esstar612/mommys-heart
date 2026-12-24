use crate::server_fns::case_contacts::CaseContactRole;

pub const CLIENT: &str = "the client";
pub const CHILD: &str = "[child]";
pub const OTHER_PARTY: &str = "[other party]";
pub const AUTHORIZED_PERSON: &str = "[authorized person]";
const EMAIL: &str = "[email removed]";
const PHONE: &str = "[phone removed]";
const DOCKET: &str = "[docket removed]";
const MIN_NAME_CHARS: usize = 2;
const DOCKET_WORDS: &[&str] = &["docket", "index"];
const CASE_WORDS: &[&str] = &["docket", "index", "case", "file", "petition"];
const NUMBER_WORDS: &[&str] = &["no", "no.", "number", "num", "num.", "#", "nos", "nos."];
const PHONE_SEPARATORS: &[char] = &[' ', '-', '.', '(', ')'];
const LEADING_PUNCTUATION: &[char] = &['(', '[', '"', '\'', '<', '#'];
const TRAILING_PUNCTUATION: &[char] = &['.', ',', ';', ':', '!', '?', ')', ']', '"', '\'', '>'];

pub fn role_mask(role: CaseContactRole) -> Option<&'static str> {
    match role {
        CaseContactRole::Client => Some(CLIENT),
        CaseContactRole::Family => Some("[family member]"),
        CaseContactRole::Referrer => Some("[referrer]"),
        CaseContactRole::HouseholdMember => Some("[household member]"),
        CaseContactRole::EmergencyContact => Some("[emergency contact]"),
        CaseContactRole::OpposingParty => Some(OTHER_PARTY),
        CaseContactRole::Other => Some("[other contact]"),
        CaseContactRole::Attorney
        | CaseContactRole::Caseworker
        | CaseContactRole::ProviderContact
        | CaseContactRole::CourtProfessional => None,
    }
}

#[derive(Default)]
pub struct Redactor {
    names: Vec<(Vec<char>, Option<&'static str>)>,
}

impl Redactor {
    pub fn new(masked: Vec<(String, &'static str)>, kept: Vec<String>) -> Self {
        let mut names: Vec<(Vec<char>, Option<&'static str>)> = Vec::new();
        let mut add = |name: &str, mask: Option<&'static str>, parts: bool| {
            let full = name.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut variants = vec![full.clone()];
            if parts {
                variants.extend(full.split(' ').map(str::to_string));
                variants.extend(full.split([' ', '-']).map(str::to_string));
            }
            for variant in variants {
                let variant = variant.trim_matches(|c: char| !c.is_alphanumeric());
                let chars: Vec<char> = variant.chars().map(lower).collect();
                if chars.len() >= MIN_NAME_CHARS && !names.iter().any(|(n, _)| *n == chars) {
                    names.push((chars, mask));
                }
            }
        };
        for name in &kept {
            add(name, None, false);
        }
        for (name, mask) in &masked {
            add(name, Some(mask), true);
        }
        names.sort_by_key(|n| std::cmp::Reverse(n.0.len()));
        Self { names }
    }

    pub fn apply(&self, text: &str) -> String {
        let text = map_tokens(text, |core, _, _| is_email(core).then(|| EMAIL.to_string()));
        let text = map_tokens(&text, mask_docket);
        self.mask_names(&mask_phones(&text))
    }

    fn mask_names(&self, text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        let lowered: Vec<char> = chars.iter().copied().map(lower).collect();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        while i < chars.len() {
            let starts_word = i == 0 || !chars[i - 1].is_alphanumeric();
            let hit = self.names.iter().find(|(name, _)| {
                starts_word
                    && lowered[i..].starts_with(name)
                    && chars.get(i + name.len()).is_none_or(|c| !c.is_alphanumeric())
            });
            match hit {
                Some((name, Some(mask))) => {
                    out.push_str(&sentence_case(mask, &out));
                    i += name.len();
                }
                Some((name, None)) => {
                    out.extend(&chars[i..i + name.len()]);
                    i += name.len();
                }
                None => {
                    out.push(chars[i]);
                    i += 1;
                }
            }
        }
        out
    }
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn sentence_case(mask: &str, before: &str) -> String {
    let starts_sentence = before
        .trim_end_matches([' ', '\t'])
        .chars()
        .last()
        .is_none_or(|c| matches!(c, '.' | '!' | '?' | ':' | '\n'));
    let mut chars = mask.chars();
    match chars.next() {
        Some(first) if starts_sentence => first.to_uppercase().chain(chars).collect(),
        _ => mask.to_string(),
    }
}

fn map_tokens(text: &str, mask: impl Fn(&str, &str, &[String]) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut before: Vec<String> = Vec::new();
    for piece in text.split_inclusive(char::is_whitespace) {
        let token = piece.trim_end();
        let core = token
            .trim_start_matches(LEADING_PUNCTUATION)
            .trim_end_matches(TRAILING_PUNCTUATION);
        let start = token.len() - token.trim_start_matches(LEADING_PUNCTUATION).len();
        let masked = (!core.is_empty()).then(|| mask(core, &token[..start], &before)).flatten();
        match masked {
            Some(replacement) => {
                out.push_str(&token[..start]);
                out.push_str(&replacement);
                out.push_str(&piece[start + core.len()..]);
            }
            None => out.push_str(piece),
        }
        if !token.is_empty() {
            before.push(token.to_lowercase());
            if before.len() > 2 {
                before.remove(0);
            }
        }
    }
    out
}

fn is_email(core: &str) -> bool {
    let Some((local, domain)) = core.rsplit_once('@') else {
        return false;
    };
    !local.is_empty()
        && domain
            .rsplit_once('.')
            .is_some_and(|(host, tld)| !host.is_empty() && tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()))
}

fn mask_docket(core: &str, lead: &str, before: &[String]) -> Option<String> {
    let (label, id, case_word, numbered) = split_label(core);
    let numbered = numbered || lead.contains('#');
    let labelled = match case_word {
        Some(word) => DOCKET_WORDS.contains(&word.as_str()) || numbered,
        None => numbered && before.last().is_some_and(|w| CASE_WORDS.contains(&w.trim_end_matches(':'))),
    };
    let docket = id.chars().any(|c| c.is_ascii_digit()) && (labelled || is_docket(id, before));
    docket.then(|| format!("{label}{DOCKET}"))
}

fn split_label(core: &str) -> (&str, &str, Option<String>, bool) {
    let alpha_run = |s: &str| s.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(s.len());
    let first = core[..alpha_run(core)].to_lowercase();
    let case_word = CASE_WORDS.contains(&first.as_str()).then_some(first);
    let mut end = case_word.as_ref().map_or(0, String::len);
    let mut numbered = false;
    loop {
        let rest = &core[end..];
        let separators = &rest[..rest.len() - rest.trim_start_matches([':', '#', '.']).len()];
        numbered |= separators.contains('#');
        end += separators.len();
        let rest = &core[end..];
        let run = alpha_run(rest);
        let is_number_word = NUMBER_WORDS.contains(&rest[..run].to_lowercase().as_str())
            && rest[run..].starts_with(|c: char| c.is_ascii_digit() || matches!(c, ':' | '#' | '.'));
        if run == 0 || !is_number_word {
            break;
        }
        numbered = true;
        end += run;
    }
    if case_word.is_none() && !numbered {
        return ("", core, None, false);
    }
    (&core[..end], &core[end..], case_word, numbered)
}

fn is_docket(core: &str, before: &[String]) -> bool {
    if !core.chars().any(|c| c.is_ascii_digit()) {
        return false;
    }
    let word = |w: &String| w.trim_end_matches(':').to_string();
    let after_keyword = match before {
        [.., last] if DOCKET_WORDS.contains(&word(last).as_str()) => true,
        [.., keyword, number] => {
            CASE_WORDS.contains(&word(keyword).as_str()) && NUMBER_WORDS.contains(&word(number).as_str())
        }
        _ => false,
    };
    after_keyword || docket_shape(core)
}

fn docket_shape(core: &str) -> bool {
    let parts: Vec<&str> = core.split(['-', '/']).collect();
    let digits = |p: &&str, min: usize, max: usize| {
        (min..=max).contains(&p.len()) && p.chars().all(|c| c.is_ascii_digit())
    };
    match parts.as_slice() {
        [letters, number, rest @ ..] if !rest.is_empty() => {
            (1..=3).contains(&letters.len())
                && letters.chars().all(|c| c.is_ascii_alphabetic())
                && digits(number, 2, 7)
                && rest.iter().all(|p| digits(p, 2, 4))
        }
        [number, year] => core.contains('/') && digits(number, 3, 7) && digits(year, 2, 4),
        _ => false,
    }
}

fn mask_phones(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        match phone_end(&chars, i) {
            Some(end) => {
                out.push_str(PHONE);
                i = end;
            }
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

fn phone_end(chars: &[char], start: usize) -> Option<usize> {
    if !(chars[start].is_ascii_digit() || matches!(chars[start], '(' | '+')) {
        return None;
    }
    let after_abbreviation = start > 1 && chars[start - 1] == '.' && chars[start - 2].is_alphabetic();
    if start > 0
        && !after_abbreviation
        && (chars[start - 1].is_alphanumeric() || matches!(chars[start - 1], '-' | '/' | '.' | '+' | '(' | '$'))
    {
        return None;
    }
    let mut groups: Vec<usize> = Vec::new();
    let mut run = 0;
    let mut end = start;
    let mut i = if chars[start].is_ascii_digit() { start } else { start + 1 };
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            run += 1;
            i += 1;
            end = i;
            continue;
        }
        if run > 0 {
            groups.push(run);
            run = 0;
        }
        let mut next = i;
        while next < chars.len() && next - i < 2 && PHONE_SEPARATORS.contains(&chars[next]) {
            next += 1;
        }
        if next > i && next < chars.len() && chars[next].is_ascii_digit() {
            i = next;
        } else {
            break;
        }
    }
    if run > 0 {
        groups.push(run);
    }
    if chars.get(end).is_some_and(|c| c.is_alphanumeric()) {
        return None;
    }
    let digits: usize = groups.iter().sum();
    let last = *groups.last()?;
    let grouped = groups.len() > 1 && groups[0] <= 3 && last == 4 && groups.iter().all(|g| *g <= 4);
    let phone = (digits == 7 && groups == [3, 4])
        || ((10..=12).contains(&digits) && (groups.len() == 1 || grouped));
    phone.then_some(end)
}
