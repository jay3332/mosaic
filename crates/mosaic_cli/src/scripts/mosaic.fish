# Completes `mosaic` in fish. Run this once:
#   mosaic completions fish > ~/.config/fish/completions/mosaic.fish

function __mosaic_complete
    set -l words (commandline -opc) (commandline -ct)
    for line in ($words[1] __complete $words[2..-1] 2>/dev/null)
        switch $line
            case \x01files
                __fish_complete_path (commandline -ct)
            case \x01folders
                __fish_complete_directories (commandline -ct) ''
            case '*'
                printf '%s\n' $line
        end
    end
end

complete -c mosaic -f -a '(__mosaic_complete)'
