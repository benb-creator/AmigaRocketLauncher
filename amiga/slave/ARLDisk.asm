;*---------------------------------------------------------------------------
;  :Modul.	ARLDisk.asm
;  :Contents.	ARL's generic slave: boots the floppy image Disk.1 as an Amiga
;		boots DF0:, under WHDLoad's Kickstart emulation. Assembled for
;		Kickstart 1.3 (ARLDisk13.slave, an Amiga 500) and, with KICK31
;		defined, for Kickstart 3.1 (ARLDisk31.slave, an Amiga 1200).
;  :Based on.	kick13.asm and kick31.asm, the example slaves of WHDLoad's
;		developer package by Wepl and JOTD (Public Domain)
;  :Copyright.	Public Domain
;  :Language.	68000 Assembler
;  :Translator.	vasmm68k_mot
;---------------------------------------------------------------------------*

	INCLUDE	whdload.i
	INCLUDE	whdmacros.i

	IFD	KICK31
CHIPMEMSIZE	= $200000	;2 MB chip memory, as an Amiga 1200
INITAGA				;AGA modes on, as the Amiga 1200's Kickstart has them
	ELSE
CHIPMEMSIZE	= $80000	;512 KB chip memory, as an Amiga 500
SETPATCH			;the patches of SetPatch 1.38
	ENDC
FASTMEMSIZE	= $80000	;512 KB expansion memory
NUMDRIVES	= 1		;DF0: only; F9 changes its disk
WPDRIVES	= %0000		;write-protected: no write reaches the images
DISKSONBOOT			;Disk.1 is in DF0: when the Kickstart boots
POINTERTICKS	= 1
BOOTEARLY
CBKEYBOARD
TRDCHANGEDISK

slv_Version	= 16
slv_Flags	= WHDLF_NoError
slv_keyexit	= $59		;F10; ARL passes QuitKey=89 anyway

	IFD	KICK31
	INCLUDE	whdload/kick31.s
	ELSE
	INCLUDE	whdload/kick13.s
	ENDC

DISKKEY		= $58		;F9

;============================================================================
; Before the Kickstart reads a disk: the number of disk images, which ARL
; passes as Custom1 (none: 0, the key does nothing).

_bootearly	lea	(_tags_disks,pc),a0
		move.l	(_resload,pc),a1
		jsr	(resload_Control,a1)
		rts

;============================================================================
; Each key the system's keyboard interrupt sees, before it is acknowledged:
; F9 puts the next disk image into DF0:, after the last one Disk.1 again.

_cb_keyboard	cmp.b	#DISKKEY,d0
		bne	.end
		moveq	#0,d1
		move.b	(_trd_disk,pc),d1
		addq.l	#1,d1
		cmp.l	(_disks,pc),d1
		bls	.change
		moveq	#1,d1
.change		cmp.b	(_trd_disk,pc),d1
		beq	.end			;a single disk
		moveq	#0,d0			;DF0:
		bsr	_trd_changedisk
.end		rts

_tags_disks	dc.l	WHDLTAG_CUSTOM1_GET
_disks		dc.l	0
		dc.l	0

;============================================================================

slv_CurrentDir	dc.b	0
	IFD	KICK31
slv_name	dc.b	"ARL floppy booter for Kickstart 40.068",0
slv_copy	dc.b	"1985-93 Commodore-Amiga Inc.",0
	ELSE
slv_name	dc.b	"ARL floppy booter for Kickstart 34.005",0
slv_copy	dc.b	"1985-87 Commodore-Amiga Inc.",0
	ENDC
slv_info	dc.b	"boots Disk.1; F9 next disk, F10 quits",0
	EVEN
