# Completes `mosaic` in bash. Add this to ~/.bashrc:
#   source <(mosaic completions bash)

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

complete -F _mosaic mosaic
