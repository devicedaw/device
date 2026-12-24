# Granular reverb and three new Grains controls

Status: Done · Spec: 048

## Problem

The Reverb had no mode that breaks its tail into grains, so an ambient wash took a Reverb and a Grains in a row, and the
grains then played over the dry sound too. Grains itself could only spread its pitch within a scale, gave every grain the
same symmetrical shape, and went on sounding for as long as its reach after the input had stopped.

## Behaviour

- **Reverb › Granular**: the tail is played back as many short overlapping grains. It still fades at **Decay**.
  - **Grain** is their length (20 to 500 ms), **Density** how many sound at once (2 to 32), **Detune** how far each may
    stray in pitch (up to 75 cents either way) and **Reverse** how many play backwards.
  - **Diffusion** smears the sound before it is cut, as in Haze.
  - The picture shows the tail as short dashes, as long as a grain. The window has the four dials in a card beside it.
- **Grains › Swell** moves the loudest point of each grain towards its end, so the grains rise like reversed ones.
- **Grains › Octaves** plays that share of the grains an octave higher or, to the left of the middle, lower.
- **Grains › Follow** makes the grains as loud as the sound coming in. They fall silent with it, also while frozen.
- **Chance** and **Spread** work in both of Grains' modes.

## Requirements

- Projects made before sound as they did: every new control starts at a setting that changes nothing.
- The level of the Granular tail doesn't depend on how many grains overlap.
- The other Reverb modes cost no more than before.

## Out of scope

- The four Granular dials as a set of their own on the card: it has room for Grain, Density and Detune.
