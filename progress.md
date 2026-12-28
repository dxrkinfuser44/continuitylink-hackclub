# day 1:
- made basic terminal to terminal comms
- need to start making proper protocols of communication
- need to set up architecture for communicating with other machines that dont rely on LAN (eg ble, tailscale, wifi-direct)
- need to set up what i will make first (probably clipboard)
- need to decide what machines i will link first
- will start with file transfer between terminals
  - this was then finished approx 20 mins later with the help of google
  - adding resilience so it doesnt quit on connection fail with a new handle func.
- added basic file transfer
- added 2 way connections (before this, you had to restart the entire program to send messages the other way)
<<<<<<< HEAD
- added folder transfer to cli tool, and a help message, and a quit command, as well as descriptions of the commands.
=======
- added folder transfer to cli tool, and a help message, and a quit command
>>>>>>> 3c15e2ed875a3ed75f8a755e77006d5b18dff393
- security feats need to be set up so that only authed connections can exchange files, not just anyone.
