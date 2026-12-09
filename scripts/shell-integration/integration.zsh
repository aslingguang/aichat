_aichat_lg_zsh() {
    if [[ -n "$BUFFER" ]]; then
        local _old=$BUFFER
        BUFFER+="⌛"
        zle -I && zle redisplay
        BUFFER=$(aichat-lg -e "$_old")
        zle end-of-line
    fi
}
zle -N _aichat_lg_zsh
bindkey '\ee' _aichat_lg_zsh