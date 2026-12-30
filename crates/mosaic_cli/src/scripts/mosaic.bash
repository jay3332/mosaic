# Completes `mosaic` in bash. Add this to ~/.bashrc:
#   eval "$(mosaic completions bash)"
# The bash of macOS is 3.2, where `source <(…)` reads nothing.

_mosaic() {
  local -a words=()
  local i word
  # Bash takes `--color=never` apart at the `=`. This puts it together again.
  for ((i = 1; i <= COMP_CWORD; i++)); do
    word=${COMP_WORDS[i]}
    if [[ $word == = && ${#words[@]} -gt 0 ]]; then
      words[${#words[@]}-1]+==
    elif [[ ${#words[@]} -gt 0 && ${words[${#words[@]}-1]} == --*= ]]; then
      words[${#words[@]}-1]+=$word
    else
      words+=("$word")
    fi
  done
  local last=${COMP_WORDS[COMP_CWORD]}
  [[ $last == = ]] && last=
  COMPREPLY=()
  while IFS=$'\t' read -r word _; do
    case $word in
      $'\001files')
        compopt -o filenames 2> /dev/null
        while IFS= read -r word; do COMPREPLY+=("$word"); done < <(compgen -f -- "$last")
        ;;
      $'\001folders')
        compopt -o filenames 2> /dev/null
        while IFS= read -r word; do COMPREPLY+=("$word"); done < <(compgen -d -- "$last")
        ;;
      --*=*) COMPREPLY+=("${word#*=}") ;;
      *) COMPREPLY+=("$word") ;;
    esac
  done < <("${COMP_WORDS[0]}" __complete "${words[@]}" 2> /dev/null)
}

if type compopt > /dev/null 2>&1; then
  complete -F _mosaic mosaic
else
  # Bash 3.2 can't say it for some words only. Without it, a space in the name of a file would end the word.
  complete -o filenames -F _mosaic mosaic
fi
