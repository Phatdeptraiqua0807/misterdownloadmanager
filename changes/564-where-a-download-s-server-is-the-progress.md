### Fixed

- Where a download's server is (the progress window's Download status tab, Properties): shown once the server answered, with its address and its round trip together. Between the connection's opening and the server's answer it showed a round trip without an address, twice too long over https, for as long as the server took to answer, and a download stopped meanwhile kept it so ([#933](https://github.com/anefzaoui/misterdownloadmanager/issues/933)).
