// Copyright © 2026 Mayank Singh. All rights reserved.
//! Deterministic wake-phrase routing ("Hey Computer ..."). No LLM involved.

#[derive(Debug, PartialEq, Eq)]
pub enum Route {
    Empty,
    Dictation(String),
    /// Wake phrase present but nothing after it.
    AgentNoPrompt,
    Agent(String),
}

const GREETINGS: &[&str] = &["hey", "hay", "hei", "heyy", "hi", "ok", "okay"];
/// The wake word. Chosen because it is a very common word the speech model spells reliably.
const WAKE_WORD: &str = "computer";

fn norm(tok: &str) -> String {
    tok.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

fn dist(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i];
        for j in 1..=b.len() { cur.push((prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + (a[i - 1] != b[j - 1]) as usize)); }
        prev = cur;
    }
    prev[b.len()]
}

/// "computer", "computers", "compuer" (one edit away).
fn is_wake_word(joined: &str) -> bool { joined.len() >= 7 && dist(joined, WAKE_WORD) <= 1 }

/// Words that make a bare leading "Computer" an unmistakable command ("Computer write a mail ...").
const COMMANDS: &[&str] = &["write", "open", "create", "make", "find", "search", "send", "draft", "summarize", "summarise",
    "translate", "rewrite", "rephrase", "remember", "tell", "what", "whats", "how", "who", "when", "where", "why", "explain",
    "show", "give", "add", "fix", "can", "could", "please", "look", "research", "compose", "reply", "generate", "list"];

/// Number of leading tokens that form "Hey Computer" (0 if none).
/// The start of speech is often clipped, so a bare leading "Computer," also counts; "Computer science" does not.
fn wake_len(tokens: &[&str]) -> usize {
    let Some(first) = tokens.first() else { return 0 };
    if is_wake_word(&norm(first)) {
        let comma = first.ends_with(',') || first.ends_with('.');
        let cmd = tokens.get(1).map(|t| COMMANDS.contains(&norm(t).as_str())).unwrap_or(false);
        return if comma || cmd || tokens.len() == 1 { 1 } else { 0 };
    }
    if !GREETINGS.contains(&norm(first).as_str()) { return 0; }
    match tokens.get(1) { Some(t) if is_wake_word(&norm(t)) => 2, _ => 0 }
}

pub fn route(text: &str) -> Route {
    let text = text.trim();
    if text.is_empty() { return Route::Empty; }
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let n = wake_len(&tokens);
    if n == 0 { return Route::Dictation(text.to_string()); }
    let rest = tokens[n..].join(" ");
    let rest = rest.trim_start_matches(|c: char| !c.is_alphanumeric()).trim().to_string();
    if rest.is_empty() { Route::AgentNoPrompt } else { Route::Agent(rest) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn agent(s: &str) -> Option<String> { if let Route::Agent(p) = route(s) { Some(p) } else { None } }
    #[test]
    fn spec_table() {
        assert!(matches!(route("Hello, how are you?"), Route::Dictation(_)));
        assert_eq!(agent("Hey Computer, open Chrome.").unwrap(), "open Chrome.");
        assert_eq!(agent("HEY COMPUTER, write an essay.").unwrap(), "write an essay.");
        assert_eq!(agent("Hey, computer write a mail").unwrap(), "write a mail");
        assert_eq!(agent("Okay computer create a folder.").unwrap(), "create a folder.");
        assert_eq!(agent("Hey Computers, do it").unwrap(), "do it");
        assert!(matches!(route("I told him to say Hey Computer."), Route::Dictation(_)));
        assert!(matches!(route("My computer is slow."), Route::Dictation(_)));
        assert!(matches!(route("Hey there, how are you"), Route::Dictation(_)));
        assert_eq!(route("Hey Computer"), Route::AgentNoPrompt);
        assert_eq!(route("Hey, Computer."), Route::AgentNoPrompt);
        assert_eq!(route("   "), Route::Empty);
        assert_eq!(agent("Computer, write a mail to my manager.").unwrap(), "write a mail to my manager.");
        assert_eq!(agent("Computer write a mail").unwrap(), "write a mail");
        assert!(matches!(route("Computer science is fun."), Route::Dictation(_)));
        assert!(matches!(route("A computer"), Route::Dictation(_)));
    }
}
