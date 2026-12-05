fn remote_im_group_reply_focus_matches(
    state: &AppState,
    contact: &RemoteImContact,
    text: &str,
) -> bool {
    let pacing = effective_remote_im_group_reply_pacing(state, contact);
    let normalized = text.to_lowercase();
    pacing
        .focus_instructions
        .iter()
        .any(|phrase| normalized.contains(&phrase.to_lowercase()))
}

fn effective_remote_im_group_reply_char_count(text: &str) -> usize {
    remote_im_strip_simple_markdown(text)
        .chars()
        .filter(|character| !character.is_whitespace())
        .count()
}
