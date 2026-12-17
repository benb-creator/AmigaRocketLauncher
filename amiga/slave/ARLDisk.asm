;*---------------------------------------------------------------------------
;  :Modul.	ARLDisk.asm
;  :Contents.	ARL's generic slave: boots a floppy image as an Amiga boots DF0:,
;		under WHDLoad's Kickstart emulation. The images are the ones
;		named by the option Custom: one disk image, or an .m3u playlist
;		of them (one name per line, relative to the playlist), all in
;		WHDLoad's data folder (option Data); without Custom Disk.1,
;		Disk.2, … Assembled for Kickstart 1.3 (ARLDisk13.slave, an
;		Amiga 500) and, with KICK31 defined, for Kickstart 3.1
;		(ARLDisk31.slave, an Amiga 1200).
;  :Based on.	kick13.asm and kick31.asm, the example slaves of WHDLoad's
;		developer package by Wepl and JOTD (Public Domain); the
;		Makefile points the emulation's disk reads at _arl_diskload.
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
DISKSONBOOT			;the first image is in DF0: when the Kickstart boots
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
CUSTOMSIZE	= 256
LISTSIZE	= 2048
MAXDISKS	= 32

;============================================================================
; Before the Kickstart reads a disk: the names of the disk images from the
; option Custom, an image or a playlist (".m3u", any case). Lines of a
; playlist that are empty or begin with "#" are not names.

_bootearly	move.l	(_resload,pc),a2
		move.l	#CUSTOMSIZE-1,d0
		moveq	#0,d1
		lea	(_arl_custom,pc),a0
		jsr	(resload_GetCustom,a2)
		lea	(_arl_custom,pc),a0
		move.l	a0,a1
.length		tst.b	(a1)+
		bne	.length
		subq.l	#1,a1			;its end
		move.l	a1,d0
		sub.l	a0,d0
		beq	.end			;no Custom: Disk.1, Disk.2, …
		lea	(_arl_names,pc),a3
		moveq	#0,d3			;names found
		moveq	#5,d1
		cmp.l	d1,d0
		bcs	.image			;shorter than "x.m3u"
		move.b	(-4,a1),d2
		lsl.l	#8,d2
		move.b	(-3,a1),d2
		lsl.l	#8,d2
		move.b	(-2,a1),d2
		lsl.l	#8,d2
		move.b	(-1,a1),d2
		or.l	#$20202020,d2		;lower case
		cmp.l	#$2e6d3375,d2		;".m3u"
		bne	.image
		move.l	a0,a4			;the playlist
		jsr	(resload_GetFileSize,a2)
		tst.l	d0
		beq	.end
		cmp.l	#LISTSIZE-1,d0
		bcc	.end			;too long for the buffer
		move.l	d0,d4
		move.l	a4,a0
		lea	(_arl_list,pc),a1
		jsr	(resload_LoadFile,a2)
		lea	(_arl_list,pc),a0
		clr.b	(a0,d4.l)
.line		move.l	a0,a1			;a line begins
.char		move.b	(a0)+,d0
		beq	.last
		cmp.b	#10,d0
		beq	.cut
		cmp.b	#13,d0
		bne	.char
.cut		clr.b	(-1,a0)
		bsr	.add
		bra	.line
.last		bsr	.add
		bra	.done
.add		tst.b	(a1)
		beq	.skip			;an empty line
		cmp.b	#$23,(a1)		;"#"
		beq	.skip			;a comment
		moveq	#MAXDISKS,d1
		cmp.l	d1,d3
		bcc	.skip
		move.l	a1,(a3)+
		addq.l	#1,d3
.skip		rts
.image		move.l	a0,(a3)
		moveq	#1,d3
.done		lea	(_arl_count,pc),a0
		move.l	d3,(a0)
.end		rts

;============================================================================
; In place of resload_DiskLoad in the emulation's trackdisk.device: disk d2
; is the image of that number in the list, read with LoadFileOffset;
; without a name WHDLoad's Disk.<d2>. In: d0 offset, d1 size, d2 disk,
; a0 destination, a1 resload. Like a resload call it keeps d2-d7/a2-a6.

_arl_diskload	movem.l	d2/a2,-(a7)
		move.l	a1,a2
		and.l	#$ff,d2
		subq.l	#1,d2
		cmp.l	(_arl_count,pc),d2
		bcc	.numbered
		exg	d0,d1			;size, offset
		move.l	a0,a1			;destination
		lea	(_arl_names,pc),a0
		lsl.l	#2,d2
		move.l	(a0,d2.l),a0		;name
		jsr	(resload_LoadFileOffset,a2)
		movem.l	(a7)+,d2/a2
		rts
.numbered	addq.l	#1,d2
		jsr	(resload_DiskLoad,a2)
		movem.l	(a7)+,d2/a2
		rts

;============================================================================
; Each key the system's keyboard interrupt sees, before it is acknowledged:
; F9 puts the next image into DF0:, after the last one the first again.

_cb_keyboard	cmp.b	#DISKKEY,d0
		bne	.end
		moveq	#0,d1
		move.b	(_trd_disk,pc),d1
		addq.l	#1,d1
		cmp.l	(_arl_count,pc),d1
		bls	.change
		moveq	#1,d1
.change		cmp.b	(_trd_disk,pc),d1
		beq	.end			;a single disk
		moveq	#0,d0			;DF0:
		bsr	_trd_changedisk
.end		rts

_arl_count	dc.l	0
_arl_names	ds.l	MAXDISKS
_arl_custom	ds.b	CUSTOMSIZE
_arl_list	ds.b	LISTSIZE
	EVEN

;============================================================================

slv_CurrentDir	dc.b	0
	IFD	KICK31
slv_name	dc.b	"ARL floppy booter for Kickstart 40.068",0
slv_copy	dc.b	"1985-93 Commodore-Amiga Inc.",0
	ELSE
slv_name	dc.b	"ARL floppy booter for Kickstart 34.005",0
slv_copy	dc.b	"1985-87 Commodore-Amiga Inc.",0
	ENDC
slv_info	dc.b	"boots the disks of Custom; F9 next disk, F10 quits",0
	EVEN
