#compdef mosaic
# Completes `mosaic` in zsh. Add this to ~/.zshrc, below `compinit`:
#   source <(mosaic completions zsh)

_mosaic() {
  local line word about
  local -a found
  while IFS= read -r line; do
    word=${line%%$'\t'*}
    about=
    [[ $line == *$'\t'* ]] && about=${line#*$'\t'}
    case $word in
      $'\001files') _files ;;
      $'\001folders') _files -/ ;;
      # A colon would end the word.
      *) found+=("${word//:/\\:}${about:+:$about}") ;;
    esac
  done < <("${words[1]}" __complete "${(@)words[2,CURRENT]}" 2> /dev/null)
  (( $#found )) && _describe mosaic found
}

if [[ ${funcstack[1]} == _mosaic ]]; then
  # It was found in a folder of `fpath`.
  _mosaic "$@"
else
  compdef _mosaic mosaic
fi
