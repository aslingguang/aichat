function _aichat_lg_fish
    set -l _old (commandline)
    if test -n $_old
        echo -n "⌛"
        commandline -f repaint
        commandline (aichat-lg -e $_old)
    end
end
bind \ee _aichat_lg_fish