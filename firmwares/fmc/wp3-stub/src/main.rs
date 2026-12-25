#![no_std]
#![no_main]
//! The Watch 3 Pro's FMC stub: the library as it is. Ember (firmwares/ember/wp3-stub) adds its own hooks to it.

#[used]
#[unsafe(link_section = ".header")]
static HEADER: fmc_wp3_stub::Header = fmc_wp3_stub::HEADER;
