# ContinuityLink

uhhh proj that tries to replicate apples continuity ecosystem mesh

i am a beginner so this might take a while and i have no clue how to do this

right now the plan is to use rusts built in std library for networking and io

apart from that idk what else to say

for now:
- basic message sending has been implemented over lan
- basic file sending has been implemented over lan

## Usage:
### install:
``cargo install --git https://github.com/dxrkinfuser44/continuitylink-hackclub``
you can use the release packaged as well, just needing to run ``chmod +x continuitylink``, then ``./continuitylink``

### use:
on one terminal, run ``continuitylink``. then on the second terminal/machine, using the first machine's ip (or 127.0.0.1 locally), run ``continuitylink <first machine's ip>``. If you instead just use ``cargo run -- <ip>``, it should work just the same, letting you still connect.
run /help for how to use it.
