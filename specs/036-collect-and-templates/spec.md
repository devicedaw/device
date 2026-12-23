# Collect All and Save, project templates

Status: Done · Spec: 036

## Problem

A project plays audio files from wherever they were dragged from. Moving it to another computer, or
tidying a sample folder, breaks it, and the only fix is relinking afterwards. And people who start
every song from the same tracks and effects rebuild them each time, or copy an old project and
delete its clips.

## Behaviour

**File › Collect All and Save** copies every audio file the project uses into the project folder and
saves. A project without a folder asks for one first, like Save. The originals stay where they are.
The message says how many files were copied, or that everything was there already, and names a file
that couldn't be copied.

**File › Save as Template…** asks for a name (the project's, to start with) and keeps the project,
with its audio, as a template. The same name replaces a template. The project itself is untouched.

The browser's **Projects** tab has two sub-tabs, **Projects** and **Templates**. Double-click a
template to start a new project from it: it is called Untitled, isn't in Open Recent and has nothing
to save until it is changed. Its first save copies the template's audio into the new project. A
template opens to its tracks, audio files and MIDI clips like a project.

## Requirements

- R1. Collecting must never move, change or delete an original file.
- R2. Files of the same name must both be kept; a file already collected must not be copied again.
- R3. Copying must not block the interface, and closing or changing the project meanwhile must be
  safe.
- R4. Undo and redo must still find a collected file.
- R5. Changing a project started from a template must never change the template.
- R6. Templates must live in the app's data folder (`Templates/<name>.dsproj`), in the project
  format.

## Acceptance checks

- A1 (R1, R2): `collecting_copies_only_what_is_elsewhere`.
- A2 (R3, R5, R6): `a_template_opens_as_a_new_project_and_saves_with_its_audio`.
- A3: self-test section `files_steps`; review state `review-files-templates`.

## Out of scope

- Collecting plugin files and presets.
- Deleting or renaming templates in the app (they are folders on disk).

## Open questions

None.
