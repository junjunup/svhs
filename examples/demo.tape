# The picture at the top of the README.
Output examples/demo.svg

Set FontSize 21
Set Width 1000
Set Height 500
Set Padding 26
Set WindowBar Colorful
Set BorderRadius 12
Set Theme "Catppuccin Mocha"
Set TypingSpeed 45ms

# svhs: light-theme "Catppuccin Latte"
# Sizes and times change with every version.
# svhs: ignore \(.* frames\)

Hide
Type "cp examples/hello.tape ${D:=$(mktemp -d)}/ && cd $D && clear"
Enter
Wait
Show

Sleep 500ms
Type "cat hello.tape"
Sleep 200ms
Enter
Wait
Sleep 1200ms
Type "svhs hello.tape"
Sleep 300ms
Enter
Wait+Screen /frames/
Wait
Sleep 1500ms
Type "svhs check hello.tape"
Sleep 300ms
Enter
Wait+Screen /ok /
Wait
Sleep 4s
